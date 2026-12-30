//! Linux Clipboard (`wl-paste`/`wl-copy` or `xclip`) + secret masking.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipEntry {
    pub text: String,
    pub secret: bool,
}

pub fn looks_secret(s: &str) -> bool {
    let t = s.trim();
    if t.len() < 8 || t.contains(' ') {
        return false;
    }
    ["sk-", "ghp_", "gho_", "glpat-", "AIza", "xoxb-", "AKIA"].iter().any(|p| t.starts_with(p))
        || (t.len() >= 14 && t.chars().any(|c| c.is_ascii_digit()) && t.chars().any(|c| c.is_ascii_alphabetic()) && t.chars().any(|c| !c.is_ascii_alphanumeric()))
}

#[derive(Default)]
pub struct LinuxClipboard {
    pub items: Vec<ClipEntry>,
    pub reveal_secrets: bool,
}

impl LinuxClipboard {
    pub fn push(&mut self, text: String) {
        if text.trim().is_empty() || self.items.first().is_some_and(|e| e.text == text) {
            return;
        }
        self.items.retain(|e| e.text != text);
        let secret = looks_secret(&text);
        self.items.insert(0, ClipEntry { text, secret });
        self.items.truncate(20);
    }
}

#[cfg(target_os = "linux")]
pub fn read_clipboard() -> Option<String> {
    let out = std::process::Command::new("wl-paste").arg("--no-newline").output()
        .or_else(|_| std::process::Command::new("xclip").args(["-o", "-selection", "clipboard"]).output())
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).into_owned();
    (!s.trim().is_empty()).then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_clipboard_masks_secrets() {
        let mut cb = LinuxClipboard::default();
        cb.push("ghp_1234567890abcdef".into());
        assert!(cb.items[0].secret);
    }
}
