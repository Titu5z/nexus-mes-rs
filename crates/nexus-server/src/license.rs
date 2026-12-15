use crate::auth::verify_secret;
use chrono::Utc;
use nexus_core::crypto::CryptoVault;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// 30 perc összesített használati korlát aktiválatlan (próba) üzemmódban.
pub const TRIAL_LIMIT_SECONDS: u64 = 1800;

/// Egyirányú Argon2id lenyomat a rendszerindítási mesterkulcshoz (a nyílt kulcs sehol nem tárolódik).
const MASTER_ACTIVATION_HASH: &str =
    "$argon2id$v=19$m=19456,t=2,p=1$4ExDkG/NAyzpOivvZk9BUA$ZVBkXyrK2aza6ImdD335wbFL+ncspsZzA9ysbTLRzpg";

const SEAL_MAGIC: &str = "NXG38";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SealPayload {
    magic: String,
    activated: bool,
    used_seconds: u64,
    host: String,
    activated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LicenseStatusDto {
    pub activated: bool,
    pub expired: bool,
    pub used_seconds: u64,
    pub remaining_seconds: u64,
    pub limit_seconds: u64,
}

pub struct LicenseGuard {
    vault_seal_path: PathBuf,
    system_seal_path: Option<PathBuf>,
    vault: CryptoVault,
    system_vault: CryptoVault,
    host_id: String,
    inner: Mutex<SealPayload>,
}

fn current_host_id() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "LOCALHOST".to_string())
        .trim()
        .to_uppercase()
}

fn derive_system_vault(host_id: &str) -> CryptoVault {
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "SVC".to_string())
        .trim()
        .to_uppercase();
    let mut hasher = Sha256::new();
    hasher.update(b"NEXUS_SYS_SEAL_V1:");
    hasher.update(host_id.as_bytes());
    hasher.update(b":");
    hasher.update(user.as_bytes());
    let digest = hasher.finalize();
    let mut key = [0u8; 32];
    key.copy_from_slice(&digest[..32]);
    CryptoVault::new(&key)
}

fn default_system_seal_path() -> Option<PathBuf> {
    std::env::var("LOCALAPPDATA")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(|base| PathBuf::from(base).join("NexusMES").join(".guard_seal.dat"))
}

impl LicenseGuard {
    pub fn load_with_paths(
        vault_seal_path: PathBuf,
        system_seal_path: Option<PathBuf>,
        vault: CryptoVault,
    ) -> Arc<Self> {
        let host_id = current_host_id();
        let system_vault = derive_system_vault(&host_id);

        let mut merged = SealPayload {
            magic: SEAL_MAGIC.into(),
            activated: false,
            used_seconds: 0,
            host: host_id.clone(),
            activated_at: None,
        };

        if let Some(p) = Self::read_encrypted(&vault_seal_path, &vault, &host_id) {
            merged.activated |= p.activated;
            merged.used_seconds = merged.used_seconds.max(p.used_seconds);
            if p.activated_at.is_some() {
                merged.activated_at = p.activated_at;
            }
        }
        if let Some(sys_path) = &system_seal_path {
            if let Some(p) = Self::read_encrypted(sys_path, &system_vault, &host_id) {
                merged.activated |= p.activated;
                merged.used_seconds = merged.used_seconds.max(p.used_seconds);
                if merged.activated_at.is_none() {
                    merged.activated_at = p.activated_at;
                }
            }
        }

        let guard = Arc::new(Self {
            vault_seal_path,
            system_seal_path,
            vault,
            system_vault,
            host_id,
            inner: Mutex::new(merged),
        });
        guard.persist();
        guard
    }

    pub fn load_and_prompt(vault_dir: &Path, vault: CryptoVault) -> Arc<Self> {
        let vault_seal = vault_dir.join(".nexus_guard.dat");
        let guard = Self::load_with_paths(vault_seal, default_system_seal_path(), vault);

        if guard.is_activated() {
            return guard;
        }

        if let Ok(env_pw) = std::env::var("NEXUS_ACTIVATE_KEY") {
            let trimmed = env_pw.trim();
            if !trimmed.is_empty() && guard.activate_with_password(trimmed).is_ok() {
                println!("✓ Rendszer sikeresen aktiválva (titkosítva mentve).");
                return guard;
            }
        }

        if std::io::stdin().is_terminal() {
            println!();
            println!("================================================================");
            println!("  NEXUS-MES Szerver Aktiválás");
            println!("  Add meg a mesterjelszót a korlátlan használathoz.");
            println!("  (Üres Enter = 30 perces próbaüzem indítása / folytatása)");
            println!("================================================================");

            for attempt in 1..=3 {
                print!("Mesterjelszó [{attempt}/3]: ");
                let _ = std::io::stdout().flush();
                let mut line = String::new();
                if std::io::stdin().read_line(&mut line).is_err() {
                    break;
                }
                // Tisztítsuk le a beírt sort a terminál képernyőről
                print!("\x1b[1A\x1b[2K");
                let _ = std::io::stdout().flush();

                let candidate = line.trim();
                if candidate.is_empty() {
                    break;
                }
                if guard.activate_with_password(candidate).is_ok() {
                    println!("✓ Aktiválás sikeres! A jogosultság titkosítva mentve (frissítések után is megmarad).");
                    return guard;
                }
                println!("✗ Hibás mesterjelszó!");
            }
            let st = guard.status();
            let rem_min = st.remaining_seconds / 60;
            let rem_sec = st.remaining_seconds % 60;
            println!(
                "ℹ Próbaüzem aktív — hátralévő összesített idő: {rem_min} perc {rem_sec} mp."
            );
        }

        guard
    }

    fn read_encrypted(path: &Path, cipher: &CryptoVault, expected_host: &str) -> Option<SealPayload> {
        let raw = fs::read_to_string(path).ok()?;
        let plain = cipher.decrypt(raw.trim()).ok()?;
        let parsed: SealPayload = serde_json::from_str(&plain).ok()?;
        if parsed.magic != SEAL_MAGIC || !parsed.host.eq_ignore_ascii_case(expected_host) {
            return None;
        }
        Some(parsed)
    }

    fn write_encrypted(path: &Path, cipher: &CryptoVault, payload: &SealPayload) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string(payload) {
            if let Ok(enc) = cipher.encrypt(&json) {
                let _ = fs::write(path, enc);
            }
        }
    }

    fn persist(&self) {
        if let Ok(guard) = self.inner.lock() {
            Self::write_encrypted(&self.vault_seal_path, &self.vault, &guard);
            if let Some(sys_path) = &self.system_seal_path {
                Self::write_encrypted(sys_path, &self.system_vault, &guard);
            }
        }
    }

    pub fn is_activated(&self) -> bool {
        self.inner.lock().map(|g| g.activated).unwrap_or(false)
    }

    pub fn is_expired(&self) -> bool {
        self.inner
            .lock()
            .map(|g| !g.activated && g.used_seconds >= TRIAL_LIMIT_SECONDS)
            .unwrap_or(true)
    }

    pub fn status(&self) -> LicenseStatusDto {
        let g = self.inner.lock().map(|x| x.clone()).unwrap_or(SealPayload {
            magic: SEAL_MAGIC.into(),
            activated: false,
            used_seconds: TRIAL_LIMIT_SECONDS,
            host: self.host_id.clone(),
            activated_at: None,
        });
        let remaining = if g.activated {
            u64::MAX
        } else {
            TRIAL_LIMIT_SECONDS.saturating_sub(g.used_seconds)
        };
        LicenseStatusDto {
            activated: g.activated,
            expired: !g.activated && g.used_seconds >= TRIAL_LIMIT_SECONDS,
            used_seconds: g.used_seconds,
            remaining_seconds: remaining,
            limit_seconds: TRIAL_LIMIT_SECONDS,
        }
    }

    pub fn activate_with_password(&self, password: &str) -> Result<LicenseStatusDto, String> {
        let candidate = password.trim();
        if candidate.is_empty() || !verify_secret(candidate, MASTER_ACTIVATION_HASH) {
            return Err("Érvénytelen mesterjelszó!".into());
        }
        {
            let mut g = self.inner.lock().map_err(|_| "Zárolási hiba".to_string())?;
            g.activated = true;
            if g.activated_at.is_none() {
                g.activated_at = Some(Utc::now().to_rfc3339());
            }
        }
        self.persist();
        Ok(self.status())
    }

    pub fn record_usage_seconds(&self, delta_sec: u64) -> LicenseStatusDto {
        {
            if let Ok(mut g) = self.inner.lock() {
                if !g.activated {
                    g.used_seconds = (g.used_seconds.saturating_add(delta_sec)).min(TRIAL_LIMIT_SECONDS + 60);
                }
            }
        }
        self.persist();
        self.status()
    }
}

pub fn spawn_license_ticker(guard: Arc<LicenseGuard>) {
    tokio::spawn(async move {
        let mut last_warn_min: u64 = 999;
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            if guard.is_activated() {
                break;
            }
            let st = guard.record_usage_seconds(5);
            if st.expired {
                if last_warn_min != 0 {
                    last_warn_min = 0;
                    tracing::error!(
                        "⛔ A 30 perces próbaüzem lejárt! Aktiválásig a szerver zárolva van."
                    );
                }
            } else {
                let rem_min = st.remaining_seconds / 60;
                if matches!(rem_min, 10 | 5 | 1) && rem_min != last_warn_min {
                    last_warn_min = rem_min;
                    tracing::warn!(
                        "⚠ Próbaüzem figyelmeztetés: kb. {rem_min} perc maradt az összesített 30 perces használati időből."
                    );
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trial_limit_persists_and_blocks_tampering() {
        let tmp = std::env::temp_dir().join(format!("nexus_lic_test_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&tmp).unwrap();
        let key = [7u8; 32];
        let vault = CryptoVault::new(&key);
        let vpath = tmp.join(".nexus_guard.dat");
        let spath = tmp.join(".sys_seal.dat");

        let g1 = LicenseGuard::load_with_paths(vpath.clone(), Some(spath.clone()), vault.clone());
        assert!(!g1.is_activated());
        assert!(!g1.is_expired());

        // 1. Titkosított fájl olvashatatlansága és manipuláció elleni védelem
        let raw = fs::read_to_string(&vpath).unwrap();
        assert!(!raw.contains("used_seconds") && !raw.contains("activated"));
        fs::write(&vpath, "TAMPERED_DATA").unwrap();
        let g_tamper = LicenseGuard::load_with_paths(vpath.clone(), None, vault.clone());
        assert!(!g_tamper.is_activated());

        // 2. 30 perc lejárata után zárol
        let g2 = LicenseGuard::load_with_paths(vpath.clone(), Some(spath.clone()), vault.clone());
        g2.record_usage_seconds(1795);
        assert!(!g2.is_expired());
        g2.record_usage_seconds(5);
        assert!(g2.is_expired());

        // Újratöltés után is emlékszik a 30 perc elhasználására
        let g3 = LicenseGuard::load_with_paths(vpath, Some(spath), vault);
        assert!(g3.is_expired());

        let _ = fs::remove_dir_all(&tmp);
    }
}
