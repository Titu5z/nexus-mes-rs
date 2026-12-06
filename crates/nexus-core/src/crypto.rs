use aes_gcm::{
    aead::{Aead, KeyInit, OsRng},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;
use std::sync::Arc;

#[derive(Clone)]
pub struct CryptoVault {
    cipher: Arc<Aes256Gcm>,
}

impl CryptoVault {
    pub fn new(master_key_32_bytes: &[u8; 32]) -> Self {
        let cipher = Aes256Gcm::new(master_key_32_bytes.into());
        Self {
            cipher: Arc::new(cipher),
        }
    }

    /// Loads the 32-byte Master Key from `NEXUS_MASTER_KEY` (Base64 or 64-char hex)
    /// or from `key_file_path` (creating and saving a new random 256-bit key if absent).
    pub fn load_or_init(key_file_path: &Path) -> Result<Self, String> {
        if let Ok(env_val) = std::env::var("NEXUS_MASTER_KEY") {
            let trimmed = env_val.trim();
            if let Ok(bytes) = B64.decode(trimmed) {
                if bytes.len() == 32 {
                    let mut arr = [0u8; 32];
                    arr.copy_from_slice(&bytes);
                    return Ok(Self::new(&arr));
                }
            }
            if let Ok(bytes) = hex::decode(trimmed) {
                if bytes.len() == 32 {
                    let mut arr = [0u8; 32];
                    arr.copy_from_slice(&bytes);
                    return Ok(Self::new(&arr));
                }
            }
            return Err("NEXUS_MASTER_KEY must be 32 bytes encoded as Base64 or 64-char Hex".into());
        }

        if key_file_path.exists() {
            let raw = fs::read_to_string(key_file_path)
                .map_err(|e| format!("Kulcsfájl olvasási hiba: {e}"))?;
            let decoded = B64
                .decode(raw.trim())
                .map_err(|e| format!("Kulcsfájl Base64 hiba: {e}"))?;
            if decoded.len() != 32 {
                return Err("A kulcsfájl nem pontosan 32 bájtos kulcsot tartalmaz".into());
            }
            let mut arr = [0u8; 32];
            arr.copy_from_slice(&decoded);
            return Ok(Self::new(&arr));
        }

        if let Some(parent) = key_file_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Kulcs könyvtár létrehozási hiba: {e}"))?;
        }
        let mut key = [0u8; 32];
        OsRng.fill_bytes(&mut key);
        fs::write(key_file_path, B64.encode(key))
            .map_err(|e| format!("Kulcsfájl mentési hiba: {e}"))?;
        Ok(Self::new(&key))
    }

    /// Titkosít egy érzékeny szöveget (pl. RFID, dolgozó neve) Base64(nonce || ciphertext) formátumba.
    pub fn encrypt(&self, plaintext: &str) -> Result<String, String> {
        let mut nonce_bytes = [0u8; 12];
        OsRng.fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);

        let ciphertext = self
            .cipher
            .encrypt(nonce, plaintext.as_bytes())
            .map_err(|e| format!("Titkosítási hiba: {e}"))?;

        let mut combined = Vec::with_capacity(12 + ciphertext.len());
        combined.extend_from_slice(&nonce_bytes);
        combined.extend_from_slice(&ciphertext);
        Ok(B64.encode(combined))
    }

    /// Dekódolja a Base64(nonce || ciphertext) formátumú mezőt.
    pub fn decrypt(&self, encoded: &str) -> Result<String, String> {
        let combined = B64
            .decode(encoded)
            .map_err(|e| format!("Base64 hiba: {e}"))?;
        if combined.len() < 13 {
            return Err("Érvénytelen titkosított adat".into());
        }
        let (nonce_bytes, ciphertext) = combined.split_at(12);
        let nonce = Nonce::from_slice(nonce_bytes);

        let plaintext = self
            .cipher
            .decrypt(nonce, ciphertext)
            .map_err(|e| format!("Dekódolási hiba: {e}"))?;
        String::from_utf8(plaintext).map_err(|e| format!("UTF-8 hiba: {e}"))
    }

    /// Determinisztikus kereső-hash (pl. RFID kártya kereséshez visszafejtés nélkül).
    pub fn blind_index(value: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(b"NEXUS_BLIND_IDX_V1:");
        hasher.update(value.trim().as_bytes());
        hex::encode(hasher.finalize())
    }
}

/// Tamper-evident SHA-256 hash lánc számítása az audit naplóhoz.
pub fn compute_audit_hash(
    prev_hash: &str,
    timestamp_ms: i64,
    actor_id: Option<i64>,
    action: &str,
    entity_type: &str,
    entity_id: &str,
    old_json: Option<&str>,
    new_json: Option<&str>,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(prev_hash.as_bytes());
    hasher.update(b"|");
    hasher.update(timestamp_ms.to_string().as_bytes());
    hasher.update(b"|");
    hasher.update(actor_id.map(|v| v.to_string()).unwrap_or_default().as_bytes());
    hasher.update(b"|");
    hasher.update(action.as_bytes());
    hasher.update(b"|");
    hasher.update(entity_type.as_bytes());
    hasher.update(b"|");
    hasher.update(entity_id.as_bytes());
    hasher.update(b"|");
    hasher.update(old_json.unwrap_or("").as_bytes());
    hasher.update(b"|");
    hasher.update(new_json.unwrap_or("").as_bytes());
    hex::encode(hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypt_decrypt_roundtrip() {
        let key = [42u8; 32];
        let vault = CryptoVault::new(&key);
        let original = "LASZLO VIKTOR TITUSZ | RFID:04A8F122";
        let enc = vault.encrypt(original).unwrap();
        assert_ne!(enc, original);
        let dec = vault.decrypt(&enc).unwrap();
        assert_eq!(dec, original);
    }

    #[test]
    fn audit_hash_is_deterministic() {
        let h1 = compute_audit_hash("GENESIS", 1700000000, Some(1), "LOGIN", "operator", "1", None, Some("{}"));
        let h2 = compute_audit_hash("GENESIS", 1700000000, Some(1), "LOGIN", "operator", "1", None, Some("{}"));
        assert_eq!(h1, h2);
        let h3 = compute_audit_hash("GENESIS", 1700000001, Some(1), "LOGIN", "operator", "1", None, Some("{}"));
        assert_ne!(h1, h3);
    }
}
