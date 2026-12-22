//! Parser for Windows toast XML payloads and URL/domain extractor for inline actions.

/// A structured action button parsed from a Windows toast `<actions><action .../></actions>` block.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToastXmlAction {
    pub content: String,
    pub arguments: String,
    pub activation_type: String,
}

/// Structured fields extracted from a Windows toast XML payload.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedToast {
    pub hero_uri: Option<String>,
    pub logo_uri: Option<String>,
    pub actions: Vec<ToastXmlAction>,
    pub urls: Vec<String>,
}

/// Unescapes standard XML entities and numeric character references in a single pass.
pub fn unescape_xml(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let Some(semi) = after.find(';') else {
            out.push('&');
            rest = after;
            continue;
        };
        let ent = &after[..semi];
        if ent.len() > 12 {
            out.push('&');
            rest = after;
            continue;
        }
        let decoded = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
            }
            _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        match decoded {
            Some(ch) => {
                out.push(ch);
                rest = &after[semi + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Parses a Windows toast XML payload into hero/logo image URIs, actions, and URLs.
pub fn parse_toast_xml(xml: &str) -> ParsedToast {
    let mut parsed = ParsedToast::default();
    let mut pos = 0;
    while let Some(rel_lt) = xml[pos..].find('<') {
        let start = pos + rel_lt;
        let after_lt = &xml[start + 1..];
        if after_lt.starts_with("!--") {
            pos = after_lt.find("-->").map_or(xml.len(), |e| start + 1 + e + 3);
            continue;
        }
        let Some(rel_gt) = after_lt.find('>') else { break };
        let tag_body = after_lt[..rel_gt].trim();
        let next_pos = start + 1 + rel_gt + 1;
        let (tag_name, attrs_str) = split_tag_name(tag_body.trim_end_matches('/').trim());
        match tag_name.to_ascii_lowercase().as_str() {
            "image" => {
                let placement = attr_value(attrs_str, "placement").unwrap_or_default().to_ascii_lowercase();
                if let Some(src) = attr_value(attrs_str, "src").filter(|u| is_supported_image_uri(u)) {
                    if placement == "hero" && parsed.hero_uri.is_none() {
                        parsed.hero_uri = Some(src);
                    } else if placement == "applogooverride" && parsed.logo_uri.is_none() {
                        parsed.logo_uri = Some(src);
                    }
                }
            }
            "action" => {
                let content = attr_value(attrs_str, "content").unwrap_or_default().trim().to_string();
                if !content.is_empty() {
                    let arguments = attr_value(attrs_str, "arguments").unwrap_or_default();
                    let activation_type = attr_value(attrs_str, "activationType").unwrap_or_else(|| "foreground".into());
                    if activation_type.eq_ignore_ascii_case("protocol")
                        && let Some(u) = sanitize_open_url(&arguments)
                    {
                        push_unique(&mut parsed.urls, u);
                    }
                    parsed.actions.push(ToastXmlAction { content, arguments, activation_type });
                }
            }
            "text" if !tag_body.ends_with('/') => {
                if let Some(close_rel) = find_close_tag(&xml[next_pos..], "text") {
                    let raw = unescape_xml(&xml[next_pos..next_pos + close_rel]);
                    for u in extract_urls(&raw) {
                        push_unique(&mut parsed.urls, u);
                    }
                    pos = next_pos + close_rel;
                    continue;
                }
            }
            _ => {}
        }
        pos = next_pos;
    }
    parsed
}

/// Detects `http://` / `https://` URLs and bare domain attributions (e.g. `app.focusday.ai`).
pub fn extract_urls(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in text.split_whitespace() {
        let tok = raw.trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '"' | '\'' | ',' | ';' | '!' | '?'));
        let tok = tok.trim_end_matches(['.', ':']);
        if tok.is_empty() {
            continue;
        }
        let lower = tok.to_ascii_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            if let Some(u) = sanitize_open_url(tok) {
                push_unique(&mut out, u);
            }
        } else if looks_like_bare_domain(tok)
            && let Some(u) = sanitize_open_url(tok)
        {
            push_unique(&mut out, u);
        }
    }
    out
}

/// Validates and normalizes a URL to `http://` or `https://` before opening externally.
pub fn sanitize_open_url(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() || s.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    let candidate = if lower.starts_with("http://") || lower.starts_with("https://") {
        s.to_string()
    } else if s.contains("://") || lower.starts_with("javascript:") || lower.starts_with("data:") || lower.starts_with("file:") || lower.starts_with("ms-") {
        return None;
    } else if looks_like_bare_domain(s) {
        format!("https://{s}")
    } else {
        return None;
    };
    let rest = candidate.split_once("://")?.1;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.split(':').next().unwrap_or("");
    if host.is_empty() || !host.contains('.') || host.starts_with('.') || host.ends_with('.') {
        return None;
    }
    Some(candidate)
}

fn is_supported_image_uri(uri: &str) -> bool {
    let s = uri.trim();
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("file:///") || lower.starts_with("file://localhost/") {
        return true;
    }
    let b = s.as_bytes();
    b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}

fn looks_like_bare_domain(tok: &str) -> bool {
    if tok.contains('@') || tok.contains('\\') || tok.contains("://") || tok.len() > 160 {
        return false;
    }
    let host = tok.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.split(':').next().unwrap_or("");
    let mut labels = host.split('.');
    let mut count = 0usize;
    let mut last = "";
    while let Some(lbl) = labels.next() {
        if lbl.is_empty() || lbl.starts_with('-') || lbl.ends_with('-') || !lbl.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return false;
        }
        last = lbl;
        count += 1;
    }
    if count < 2 || last.len() < 2 || !last.chars().all(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    const IGNORE_EXT: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "svg", "ico", "bmp", "exe", "dll", "json", "toml", "txt", "md", "rs", "log", "zip", "pdf"];
    !IGNORE_EXT.contains(&last.to_ascii_lowercase().as_str())
}

fn split_tag_name(s: &str) -> (&str, &str) {
    match s.find(char::is_whitespace) {
        Some(i) => (&s[..i], s[i..].trim()),
        None => (s, ""),
    }
}

fn find_close_tag(haystack: &str, name: &str) -> Option<usize> {
    let needle = format!("</{name}");
    haystack.to_ascii_lowercase().find(&needle)
}

fn attr_value(attrs: &str, wanted: &str) -> Option<String> {
    let mut s = attrs;
    while !s.is_empty() {
        s = s.trim_start();
        let eq = s.find('=')?;
        let key = s[..eq].trim();
        let rest = s[eq + 1..].trim_start();
        let quote = rest.chars().next()?;
        if quote != '"' && quote != '\'' {
            return None;
        }
        let body = &rest[1..];
        let end = body.find(quote)?;
        let val = &body[..end];
        if key.eq_ignore_ascii_case(wanted) {
            return Some(unescape_xml(val));
        }
        s = &body[end + 1..];
    }
    None
}

fn push_unique(list: &mut Vec<String>, val: String) {
    if !list.iter().any(|x| x.eq_ignore_ascii_case(&val)) {
        list.push(val);
    }
}

/// Builds intelligent default inline action labels when raw toast XML actions are unavailable.
pub(crate) fn build_default_actions(app: &str, title: &str, body: &str, attribution: &str) -> Vec<String> {
    let mut actions = Vec::with_capacity(4);
    if !app.is_empty() {
        actions.push("Open".into());
    }
    if !extract_urls(&format!("{attribution} {title} {body}")).is_empty() {
        actions.push("Open URL".into());
    }
    let a = app.to_ascii_lowercase();
    let msg = ["teams", "slack", "discord", "whatsapp", "telegram", "signal", "messages", "phone link", "messenger", "outlook", "mail"]
        .iter()
        .any(|k| a.contains(k));
    if actions.len() < 3 {
        actions.push(if msg { "Reply" } else { "Snooze" }.into());
    }
    if actions.len() < 3 {
        actions.push("Mark Read".into());
    }
    actions.push("Dismiss".into());
    actions
}

#[cfg(test)]
#[path = "toast_xml_tests.rs"]
mod tests;
