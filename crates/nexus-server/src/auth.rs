use crate::error::{AppError, AppResult};
use crate::state::AppState;
use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use axum::{
    async_trait,
    extract::{ConnectInfo, FromRequestParts},
    http::{header, HeaderMap, request::Parts},
};
use chrono::{Duration, Utc};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use nexus_core::permissions::PERM_ADMIN_FULL_SYSTEM;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::net::SocketAddr;

pub fn normalize_ip_str(raw: &str) -> String {
    let trimmed = raw.split(',').next().unwrap_or("").trim();
    trimmed
        .strip_prefix("::ffff:")
        .unwrap_or(trimmed)
        .to_string()
}

pub fn resolve_client_ip(headers: &HeaderMap, connect_info: Option<&ConnectInfo<SocketAddr>>) -> String {
    if let Some(xff) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
        let norm = normalize_ip_str(xff);
        if !norm.is_empty() {
            return norm;
        }
    }
    if let Some(ci) = connect_info {
        return normalize_ip_str(&ci.0.ip().to_string());
    }
    "127.0.0.1".to_string()
}

#[derive(Debug, Clone)]
pub struct PeerIp(pub String);

#[async_trait]
impl<S> FromRequestParts<S> for PeerIp
where
    S: Send + Sync,
{
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let ci = parts.extensions.get::<ConnectInfo<SocketAddr>>();
        Ok(PeerIp(resolve_client_ip(&parts.headers, ci)))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JwtClaims {
    pub sub: i64, // operator_id
    pub code: String,
    pub role: String,
    pub session_id: i64,
    pub exp: usize,
}

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub operator_id: i64,
    pub code: String,
    pub full_name: String,
    pub role_code: String,
    pub session_id: i64,
    pub permissions: Vec<String>,
    pub source_ip: String,
}

impl AuthUser {
    pub fn has_perm(&self, perm: &str) -> bool {
        self.permissions.iter().any(|p| p == PERM_ADMIN_FULL_SYSTEM || p == perm)
    }

    pub fn require_perm(&self, perm: &str) -> AppResult<()> {
        if self.has_perm(perm) {
            Ok(())
        } else {
            Err(AppError::Forbidden(format!("Hiányzó jogosultság: {perm}")))
        }
    }

    pub fn require_any(&self, perms: &[&str]) -> AppResult<()> {
        if perms.iter().any(|p| self.has_perm(p)) {
            Ok(())
        } else {
            Err(AppError::Forbidden(format!(
                "Hiányzó jogosultságok egyike: {}",
                perms.join(", ")
            )))
        }
    }
}

pub fn hash_secret(secret: &str) -> Result<String, String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(secret.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| format!("Argon2 hash hiba: {e}"))
}

pub fn verify_secret(secret: &str, hash_str: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash_str) else {
        return false;
    };
    Argon2::default()
        .verify_password(secret.as_bytes(), &parsed)
        .is_ok()
}

pub fn create_jwt(
    secret: &str,
    operator_id: i64,
    code: &str,
    role: &str,
    session_id: i64,
    expiry_hours: i64,
) -> AppResult<String> {
    let exp = (Utc::now() + Duration::hours(expiry_hours)).timestamp() as usize;
    let claims = JwtClaims {
        sub: operator_id,
        code: code.to_string(),
        role: role.to_string(),
        session_id,
        exp,
    };
    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|e| AppError::Internal(format!("JWT hiba: {e}")))
}

#[async_trait]
impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let auth_header = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| AppError::Unauthorized("Hiányzó Authorization fejléc".into()))?;

        let token = auth_header
            .strip_prefix("Bearer ")
            .ok_or_else(|| AppError::Unauthorized("Érvénytelen Bearer token formátum".into()))?;

        let decoded = decode::<JwtClaims>(
            token,
            &DecodingKey::from_secret(state.jwt_secret.as_bytes()),
            &Validation::default(),
        )
        .map_err(|e| AppError::Unauthorized(format!("Érvénytelen vagy lejárt token: {e}")))?;

        let claims = decoded.claims;

        // Check active session (supports OLM Force Logout & Single-Session Kickout!)
        let sess_row = sqlx::query("SELECT is_active, terminated_reason FROM user_sessions WHERE id = ?")
            .bind(claims.session_id)
            .fetch_optional(&state.db)
            .await?;

        let (is_active, term_reason): (i64, Option<String>) = sess_row
            .map(|r| (r.get::<i64, _>("is_active"), r.get("terminated_reason")))
            .unwrap_or((0, None));
        if is_active != 1 {
            let msg = term_reason
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| {
                    "A munkamenet lezárva vagy kényszerítetten kiléptetve (OLM/Admin).".into()
                });
            return Err(AppError::Unauthorized(msg));
        }

        let op_row = sqlx::query(
            "SELECT o.id, o.code, o.full_name_enc, o.role_code, o.active, o.custom_permissions_json, r.permissions_json
             FROM operators o
             JOIN roles r ON r.code = o.role_code
             WHERE o.id = ?",
        )
        .bind(claims.sub)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::Unauthorized("A felhasználó nem létezik".into()))?;

        let active: i64 = op_row.get("active");
        if active != 1 {
            return Err(AppError::Unauthorized("A felhasználó inaktív".into()));
        }

        let full_name_enc: String = op_row.get("full_name_enc");
        let full_name = state
            .vault
            .decrypt(&full_name_enc)
            .unwrap_or_else(|_| claims.code.clone());
        let perms_json: String = op_row.get("permissions_json");
        let custom_json: String = op_row.get("custom_permissions_json");
        let mut permissions: Vec<String> = serde_json::from_str(&perms_json).unwrap_or_default();
        let custom_perms: Vec<String> = serde_json::from_str(&custom_json).unwrap_or_default();
        for cp in custom_perms {
            if !permissions.contains(&cp) {
                permissions.push(cp);
            }
        }

        let ci = parts.extensions.get::<ConnectInfo<SocketAddr>>();
        let source_ip = resolve_client_ip(&parts.headers, ci);

        Ok(AuthUser {
            operator_id: op_row.get("id"),
            code: op_row.get("code"),
            full_name,
            role_code: op_row.get("role_code"),
            session_id: claims.session_id,
            permissions,
            source_ip,
        })
    }
}
