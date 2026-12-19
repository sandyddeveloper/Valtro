//! The AI tab: well-known assistants and user-added apps or websites.

mod motion;
pub mod panel;
mod panel_motion;
pub mod prompts;
#[cfg(test)]
mod panel_tests;
#[cfg(test)]
mod tests;

use crate::config::{AiApp, AiCfg};
use crate::settings::edit::toml_string;
use crate::taskbar::pins::valid_app_id;
use crate::ui::brand::Brand;

pub struct Link {
    /// How `ai.hidden` names it.
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    pub brand: Brand,
}

const fn link(id: &'static str, name: &'static str, brand: Brand, url: &'static str) -> Link {
    Link { id, name, url, brand }
}

pub const LINKS: [Link; 14] = [
    link("chatgpt", "ChatGPT", Brand::ChatGpt, "https://chatgpt.com/"),
    link("claude", "Claude", Brand::Claude, "https://claude.ai/"),
    link("gemini", "Gemini", Brand::Gemini, "https://gemini.google.com/"),
    link("perplexity", "Perplexity", Brand::Perplexity, "https://www.perplexity.ai/"),
    link("copilot", "Copilot", Brand::Copilot, "https://copilot.microsoft.com/"),
    link("grok", "Grok", Brand::Grok, "https://grok.com/"),
    link("deepseek", "DeepSeek", Brand::DeepSeek, "https://chat.deepseek.com/"),
    link("meta", "Meta AI", Brand::MetaAi, "https://www.meta.ai/"),
    link("mistral", "Mistral", Brand::Mistral, "https://chat.mistral.ai/"),
    link("qwen", "Qwen", Brand::Qwen, "https://chat.qwen.ai/"),
    link("kimi", "Kimi", Brand::Kimi, "https://www.kimi.com/"),
    link("notebooklm", "NotebookLM", Brand::NotebookLm, "https://notebooklm.google.com/"),
    link("poe", "Poe", Brand::Poe, "https://poe.com/"),
    link("huggingchat", "HuggingChat", Brand::HuggingFace, "https://huggingface.co/chat/"),
];

pub const MAX_TILES: usize = 21;
const MAX_NAME: usize = 24;
const APPS_FOLDER: &str = r"shell:AppsFolder\";

#[derive(Clone, Debug, PartialEq)]
pub enum Face {
    Brand(Brand),
    App(String),
    Site,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub key: String,
    pub name: String,
    pub target: String,
    pub face: Face,
}

pub fn app_order_key(target: &str) -> String {
    format!("app:{}", target.trim().to_ascii_lowercase())
}

#[derive(Clone, Copy)]
pub enum Entry<'a> {
    BuiltIn(&'static Link),
    Own(usize, &'a AiApp),
}

impl Entry<'_> {
    pub fn order_key(&self) -> String {
        match self {
            Entry::BuiltIn(link) => link.id.to_string(),
            Entry::Own(_, app) => app_order_key(&app.target),
        }
    }
}

pub fn ordered_entries(cfg: &AiCfg) -> Vec<Entry<'_>> {
    let mut all: Vec<(usize, Entry<'_>)> = Vec::with_capacity(LINKS.len() + cfg.apps.len());
    for (index, link) in LINKS.iter().enumerate() {
        all.push((index, Entry::BuiltIn(link)));
    }
    for (index, app) in cfg.apps.iter().enumerate() {
        all.push((LINKS.len() + index, Entry::Own(index, app)));
    }
    all.sort_by_key(|(default_index, entry)| {
        let key = entry.order_key();
        let pos = cfg.order.iter().position(|saved| saved.eq_ignore_ascii_case(&key)).unwrap_or(usize::MAX);
        (pos, *default_index)
    });
    all.into_iter().map(|(_, entry)| entry).collect()
}

pub fn reordered(saved: &[String], shown: &[String]) -> Vec<String> {
    let mut next = shown.iter().cloned();
    let mut seen: Vec<String> = Vec::with_capacity(saved.len());
    let mut out = Vec::with_capacity(saved.len().max(shown.len()));
    for key in saved {
        if seen.iter().any(|prior| prior.eq_ignore_ascii_case(key)) {
            continue;
        }
        seen.push(key.clone());
        if shown.iter().any(|shown_key| shown_key.eq_ignore_ascii_case(key)) {
            out.extend(next.next());
        } else {
            out.push(key.clone());
        }
    }
    out.extend(next);
    out
}

pub fn tiles(cfg: &AiCfg) -> Vec<Tile> {
    ordered_entries(cfg)
        .into_iter()
        .filter_map(|entry| match entry {
            Entry::BuiltIn(link) if !is_hidden(cfg, link.id) => Some(Tile {
                key: link.id.into(),
                name: link.name.into(),
                target: link.url.into(),
                face: Face::Brand(link.brand),
            }),
            Entry::Own(_, app) if opens(&app.target) => Some(Tile {
                key: app_order_key(&app.target),
                name: app.name.chars().take(MAX_NAME).collect(),
                target: app.target.clone(),
                face: if is_site(&app.target) { Face::Site } else { Face::App(app.target.clone()) },
            }),
            _ => None,
        })
        .take(MAX_TILES)
        .collect()
}

pub fn is_hidden(cfg: &AiCfg, id: &str) -> bool {
    cfg.hidden.iter().any(|h| h == id)
}

pub fn has_room(cfg: &AiCfg) -> bool {
    tiles(cfg).len() < MAX_TILES
}

pub fn is_site(target: &str) -> bool {
    let t = target.to_ascii_lowercase();
    (t.starts_with("https://") || t.starts_with("http://")) && site_host(target).is_some()
}

pub fn opens(target: &str) -> bool {
    if is_site(target) {
        return true;
    }
    if let Some(id) = target.strip_prefix(APPS_FOLDER) {
        return valid_app_id(id);
    }
    is_program_path(target)
}

fn is_program_path(t: &str) -> bool {
    let b = t.as_bytes();
    let lower = t.to_ascii_lowercase();
    b.len() > 3 && b[0].is_ascii_alphabetic() && &t[1..3] == ":\\" && (lower.ends_with(".exe") || lower.ends_with(".lnk")) && !t.contains('"')
}

fn site_host(url: &str) -> Option<&str> {
    let rest = url.split_once("://")?.1;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit('@').next()?.split(':').next()?;
    let ok = host.contains('.') && !host.starts_with('.') && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    ok.then_some(host)
}

fn site_name(host: &str) -> String {
    let labels: Vec<&str> = host.split('.').collect();
    let main = labels.len().checked_sub(2).map_or(labels[0], |i| labels[i]);
    let mut c = main.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

pub fn from_paste(text: &str) -> Option<AiApp> {
    let t = text.trim().trim_matches('"').trim();
    if t.contains(['\r', '\n']) {
        return None;
    }
    if is_site(t) {
        return Some(AiApp { name: site_name(site_host(t)?), target: t.to_string() });
    }
    if !is_program_path(t) || !std::path::Path::new(t).is_file() {
        return None;
    }
    let name = std::path::Path::new(t).file_stem()?.to_string_lossy().chars().take(MAX_NAME).collect();
    Some(AiApp { name, target: t.to_string() })
}

const ASSISTANTS: [&str; 22] = [
    "chatgpt", "claude", "copilot", "gemini", "perplexity", "deepseek", "grok", "mistral", "le chat", "qwen", "kimi", "poe",
    "lm studio", "ollama", "jan", "msty", "opencode", "gpt4all", "anythingllm", "chatbox", "cherry studio", "meta ai",
];

pub fn looks_like_assistant(name: &str) -> bool {
    let n = name.to_lowercase();
    let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    ASSISTANTS.iter().any(|w| {
        n.match_indices(w).any(|(i, _)| edge(n[..i].chars().next_back()) && edge(n[i + w.len()..].chars().next()))
    })
}

pub fn found(apps: &[(String, String)], cfg: &AiCfg) -> Vec<AiApp> {
    let mut out: Vec<AiApp> = apps
        .iter()
        .filter(|(name, id)| looks_like_assistant(name) && valid_app_id(id))
        .map(|(name, id)| AiApp { name: name.chars().take(MAX_NAME).collect(), target: format!("{APPS_FOLDER}{id}") })
        .filter(|a| !cfg.apps.iter().any(|b| b.target.eq_ignore_ascii_case(&a.target)))
        .collect();
    out.sort_by_key(|a| a.name.to_lowercase());
    out.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    out
}

pub fn apps_toml(list: &[AiApp]) -> String {
    let items: Vec<String> = list.iter().map(|a| format!("{{ name = {}, target = {} }}", toml_string(&a.name), toml_string(&a.target))).collect();
    format!("[{}]", items.join(", "))
}
