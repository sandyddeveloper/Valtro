//! macOS Clipboard history (`pbpaste` / `pbcopy`) and secret masking.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipEntry {
    pub text: String,
    pub secret: bool,
}

/// Detects likely passwords, tokens, or API keys so they are masked by default.
pub fn looks_secret(s: &str) -> bool {
    let t = s.trim();
    if t.len() < 8 || t.contains(' ') {
        return false;
    }
    let prefixes = ["sk-", "ghp_", "gho_", "glpat-", "AIza", "xoxb-", "AKIA"];
    if prefixes.iter().any(|p| t.starts_with(p)) {
        return true;
    }
    let has_digit = t.chars().any(|c| c.is_ascii_digit());
    let has_alpha = t.chars().any(|c| c.is_ascii_alphabetic());
    let has_sym = t.chars().any(|c| !c.is_ascii_alphanumeric());
    t.len() >= 14 && has_digit && has_alpha && has_sym
}

pub fn mask_preview(s: &str) -> String {
    let count = s.chars().count().min(12);
    "•".repeat(count.max(6))
}

#[derive(Default)]
pub struct MacClipboard {
    pub items: Vec<ClipEntry>,
    pub reveal_secrets: bool,
}

impl MacClipboard {
    pub fn push(&mut self, text: String) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        if self.items.first().is_some_and(|e| e.text == text) {
            return;
        }
        self.items.retain(|e| e.text != text);
        let secret = looks_secret(trimmed);
        self.items.insert(0, ClipEntry { text, secret });
        self.items.truncate(20);
    }
}

#[cfg(target_os = "macos")]
pub fn read_system_clipboard() -> Option<String> {
    let out = std::process::Command::new("pbpaste").output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout).into_owned();
    (!s.trim().is_empty()).then_some(s)
}

#[cfg(target_os = "macos")]
pub fn write_system_clipboard(text: &str) {
    use std::io::Write;
    if let Ok(mut child) = std::process::Command::new("pbcopy").stdin(std::process::Stdio::piped()).spawn() {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_dedups_and_masks_api_tokens() {
        let mut cb = MacClipboard::default();
        cb.push("hello world".into());
        cb.push("sk-1234567890abcdef".into());
        cb.push("hello world".into());
        assert_eq!(cb.items.len(), 2);
        assert_eq!(cb.items[0].text, "hello world");
        assert!(!cb.items[0].secret);
        assert!(cb.items[1].secret);
        assert!(mask_preview(&cb.items[1].text).starts_with('•'));
    }
}
