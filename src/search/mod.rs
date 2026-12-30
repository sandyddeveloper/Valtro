//! Quick search: apps, Windows' settings pages and files by name, as you type.

pub mod calc;
#[cfg(test)]
mod calc_tests;
pub mod convert;
pub mod index;
#[cfg(test)]
mod index_tests;
mod local;
pub mod pages;
pub mod palette;
pub mod panel;
pub mod recent;
pub mod shell;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use crate::i18n::{Lang, tr, trf};
use local::local_page;
use pages::PAGES;

#[derive(Clone, Debug, PartialEq)]
pub struct AppItem {
    pub name: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    App(String),
    Page(&'static str),
    File(String),
    Web(String),
    Answer(String),
    Color(crate::config::Rgba, String),
    PhoneFile { id: String, name: String, size: u64 },
    TodoItem(u64),
    NoteItem(u64),
    Tab(crate::panels::PanelId),
    Command(palette::PaletteCmd),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub name: String,
    pub detail: String,
    pub target: Target,
}

impl Found {
    pub fn shown_name(&self) -> &str {
        match self.target {
            Target::Page(_) | Target::Tab(_) | Target::Command(_) => tr(&self.name),
            _ => &self.name,
        }
    }

    pub fn shown_detail(&self) -> &str {
        match self.target {
            Target::File(_) => &self.detail,
            _ => tr(&self.detail),
        }
    }
}

#[derive(Debug)]
pub enum News {
    Apps(Vec<AppItem>),
    Files { asked: u64, paths: Option<Vec<String>> },
    Icon { of: String, size: (u32, u32), pixels: Vec<u8> },
}

const MOST: usize = 14;
const PAGE_AFTER: u32 = 2;
const FILE_AFTER: u32 = 4;
const SAME_NAME: usize = 2;

pub fn score(name: &str, query: &str) -> Option<u32> {
    let (name, query) = (name.to_lowercase(), query.trim().to_lowercase());
    if query.is_empty() {
        return None;
    }
    if name == query {
        return Some(0);
    }
    if name.starts_with(&query) {
        return Some(10);
    }
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let asked: Vec<&str> = query.split_whitespace().collect();
    if asked.iter().all(|q| words.iter().any(|w| w.starts_with(q))) {
        return Some(20);
    }
    let initials: String = words.iter().filter_map(|w| w.chars().next()).collect();
    if query.chars().count() > 1 && initials.starts_with(&query) {
        return Some(30);
    }
    (query.chars().count() > 2 && asked.iter().all(|q| name.contains(q))).then_some(50)
}

pub fn split_path(path: &str) -> (&str, &str) {
    path.rsplit_once('\\').map_or((path, ""), |(dir, name)| (name, dir))
}

fn short_folder(dir: &str) -> String {
    let parts: Vec<&str> = dir.split('\\').collect();
    match parts.as_slice() {
        [drive, _, .., a, b] => format!("{drive}\\…\\{a}\\{b}"),
        _ => dir.to_string(),
    }
}

pub fn rank(apps: &[AppItem], files: &[String], query: &str) -> Vec<Found> {
    rank_in(apps, files, query, crate::i18n::current())
}

fn rank_in(apps: &[AppItem], files: &[String], query: &str, lang: Lang) -> Vec<Found> {
    let query = query.trim();
    if query.is_empty() {
        return Vec::new();
    }
    let of_apps = apps.iter().filter_map(|a| {
        let s = score(&a.name, query)?;
        Some((s, Found { name: a.name.clone(), detail: k!("App").into(), target: Target::App(a.id.clone()) }))
    });
    let local = local_page(lang, query);
    let of_pages = PAGES.iter().filter_map(|p| {
        let named = score(tr(p.name), query).into_iter().chain(score(p.name, query)).min();
        let alias = if local == Some(p.name) { Some(5) } else { None };
        let s = named.into_iter().chain(alias).min().or_else(|| p.also.split(',').filter_map(|w| score(w, query)).min().map(|s| s + 5))?;
        Some((s + PAGE_AFTER, Found { name: p.name.into(), detail: k!("Settings").into(), target: Target::Page(p.address) }))
    });
    let mut seen: HashMap<String, usize> = HashMap::new();
    let of_files = files.iter().filter_map(|path| {
        let (name, dir) = split_path(path);
        let times = seen.entry(name.to_lowercase()).or_default();
        *times += 1;
        let s = score(name, query).unwrap_or(40).max(10);
        (*times <= SAME_NAME).then(|| (s + FILE_AFTER, Found { name: name.into(), detail: short_folder(dir), target: Target::File(path.clone()) }))
    });
    let of_phone = crate::phone::cached_entries()
        .into_iter()
        .filter(|e| !e.is_dir)
        .filter_map(|e| {
            let s = score(&e.name, query)?;
            Some((
                s + PAGE_AFTER + 2,
                Found {
                    name: e.name.clone(),
                    detail: k!("Phone").into(),
                    target: Target::PhoneFile { id: e.id, name: e.name, size: e.size },
                },
            ))
        });
    let of_todos = crate::kept::load::<Vec<crate::todo::Todo>>(&crate::config::data_dir().join("todos.json"))
        .into_iter()
        .filter(|t| !t.done)
        .filter_map(|t| {
            let s = score(&t.text, query)?;
            Some((s + PAGE_AFTER + 3, Found { name: t.text, detail: k!("Todo").into(), target: Target::TodoItem(t.id) }))
        });
    let of_notes = crate::kept::load::<Vec<crate::notes::Note>>(&crate::config::data_dir().join("notes.json"))
        .into_iter()
        .filter(|n| !n.is_blank() && !n.is_trashed())
        .filter_map(|n| {
            let s = score(n.title(), query)?;
            Some((s + PAGE_AFTER + 3, Found { name: n.title().to_string(), detail: k!("Notes").into(), target: Target::NoteItem(n.id) }))
        });
    let of_tabs = crate::config::PANELS.iter().filter_map(|name| {
        let id = crate::panels::PanelId::from_config_name(name)?;
        let title = id.title();
        let s = score(tr(title), query).into_iter().chain(score(title, query)).chain(score(name, query)).min()?;
        Some((s + PAGE_AFTER, Found { name: title.into(), detail: k!("Tab").into(), target: Target::Tab(id) }))
    });
    let of_cmds = palette::rank_commands(query);
    if query.starts_with('>') {
        return of_cmds.into_iter().map(|(_, f)| f).take(MOST).collect();
    }
    let mut all: Vec<(u32, Found)> = of_apps.chain(of_pages).chain(of_tabs).chain(of_cmds).chain(of_files).chain(of_phone).chain(of_todos).chain(of_notes).collect();
    all.sort_by_key(|(s, _)| *s);
    let web = Found { name: trf("Search the web for “{}”", &[&query]), detail: String::new(), target: Target::Web(query.into()) };
    let answer = convert::eval_smart(query)
        .or_else(|| calc::eval(query).map(|v| Found { name: format!("= {}", calc::shown(v)), detail: k!("Copy").into(), target: Target::Answer(calc::shown(v)) }));
    answer.into_iter().chain(all.into_iter().map(|(_, f)| f).take(MOST)).chain([web]).collect()
}
