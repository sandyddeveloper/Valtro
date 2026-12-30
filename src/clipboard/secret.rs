//! DPAPI per-user encryption service for private clipboard entries and sealed local stores.

use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

const PREFIX: &str = "dpapi:";

/// Encapsulates Windows DPAPI data protection scoped to the current user account.
pub struct SecretCipher;

impl SecretCipher {
    fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr() as *mut u8 }
    }

    fn take_blob(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        unsafe {
            let slice = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            let _ = LocalFree(Some(HLOCAL(out.pbData as *mut _)));
            slice
        }
    }

    /// Encrypts (`encrypt = true`) or decrypts (`encrypt = false`) raw bytes for this user.
    pub fn transform(bytes: &[u8], encrypt: bool) -> Option<Vec<u8>> {
        let input = Self::blob(bytes);
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe {
            if encrypt {
                CryptProtectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            } else {
                CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            }
        }
        .ok()?;
        Some(Self::take_blob(out))
    }

    /// Seals plaintext into a `dpapi:` hex-encoded string.
    pub fn seal_text(text: &str) -> Option<String> {
        let cipher = Self::transform(text.as_bytes(), true)?;
        let hex: String = cipher.iter().map(|b| format!("{b:02x}")).collect();
        Some(format!("{PREFIX}{hex}"))
    }

    /// Unseals a `dpapi:` string back to UTF-8 plaintext.
    pub fn unseal_text(sealed: &str) -> Option<String> {
        let hex = sealed.strip_prefix(PREFIX)?;
        if hex.len() % 2 != 0 {
            return None;
        }
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
            .collect::<Option<_>>()?;
        String::from_utf8(Self::transform(&bytes, false)?).ok()
    }
}

/// Returns `true` if `text` looks like an API key, token, private key, or password.
pub fn looks_like_secret(text: &str) -> bool {
    let t = text.trim();
    if t.len() < 8 {
        return false;
    }
    let prefixes = ["sk-", "ghp_", "github_pat_", "xoxb-", "xoxp-", "AIza", "AKIA", "Bearer ", "-----BEGIN "];
    if prefixes.iter().any(|p| t.starts_with(p) || t.contains(p)) {
        return true;
    }
    let low = t.to_ascii_lowercase();
    (low.contains("password=") || low.contains("api_key=") || low.contains("secret="))
        || (t.starts_with("eyJ") && t.matches('.').count() == 2 && t.len() >= 24)
}

/// Masks a secret string for safe on-screen display while keeping a 4-char hint.
pub fn mask_secret(text: &str) -> String {
    let t = text.trim();
    let keep: String = t.chars().take(4).collect();
    format!("{keep}••••••••••••")
}

pub fn protect(bytes: &[u8], on: bool) -> Option<Vec<u8>> {
    SecretCipher::transform(bytes, on)
}

pub fn seal(text: &str) -> Option<String> {
    SecretCipher::seal_text(text)
}

pub fn unseal(sealed: &str) -> Option<String> {
    SecretCipher::unseal_text(sealed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_and_masks_common_secrets() {
        assert!(looks_like_secret("sk-proj-1234567890abcdef"));
        assert!(looks_like_secret("ghp_1234567890abcdefghij"));
        assert!(looks_like_secret("eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTYifQ.sig12345"));
        assert!(!looks_like_secret("hello world meeting notes"));
        assert!(mask_secret("sk-proj-1234567890").starts_with("sk-p••••"));
    }

    #[test]
    fn seal_round_trips_and_hides_the_text() {
        let s = seal("hunter2").unwrap();
        assert!(s.starts_with(PREFIX));
        assert!(!s.contains("hunter2"));
        assert_eq!(unseal(&s).as_deref(), Some("hunter2"));
    }

    #[test]
    fn unseal_rejects_tampered_or_plain_text() {
        assert_eq!(unseal("hunter2"), None);
        assert_eq!(unseal("dpapi:zz"), None);
        let mut s = seal("x").unwrap();
        let tail = if s.ends_with("00") { "ff" } else { "00" };
        s.replace_range(s.len() - 2.., tail);
        assert_eq!(unseal(&s), None);
    }
}
