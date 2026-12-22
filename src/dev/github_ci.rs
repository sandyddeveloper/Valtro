//! GitHub Actions workflow run watcher using ETag (`304 Not Modified`) caching
//! and adaptive polling (2–3m idle, 20s only while a workflow run is `in_progress`).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use chrono::DateTime;

use crate::net::Net;

#[derive(Clone, Debug, PartialEq)]
pub struct CiRunStatus {
    pub repo: String,
    pub workflow: String,
    pub title: String,
    pub status: String,
    pub conclusion: String,
    pub elapsed_s: Option<i64>,
    pub html_url: String,
}

impl CiRunStatus {
    pub fn is_building(&self) -> bool {
        matches!(self.status.as_str(), "in_progress" | "queued" | "waiting")
    }

    pub fn summary(&self) -> String {
        let short = self.repo.split('/').next_back().unwrap_or(&self.repo);
        if self.is_building() {
            match self.elapsed_s {
                Some(s) if s >= 60 => format!("{short}: Building {}m{}s", s / 60, s % 60),
                Some(s) => format!("{short}: Building {s}s"),
                None => format!("{short}: Building…"),
            }
        } else {
            let mark = match self.conclusion.as_str() {
                "success" => "✓",
                "failure" | "timed_out" => "✗",
                "cancelled" => "⊘",
                _ => "•",
            };
            let state = if self.conclusion.is_empty() { self.status.as_str() } else { self.conclusion.as_str() };
            format!("{mark} {short} · {} ({state})", self.workflow)
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct CiSnapshot {
    pub runs: Vec<CiRunStatus>,
    pub error: Option<String>,
}

pub fn parse_github_runs(repo: &str, v: &serde_json::Value, now_unix: i64) -> Vec<CiRunStatus> {
    let Some(arr) = v.get("workflow_runs").and_then(|r| r.as_array()) else { return Vec::new() };
    arr.iter().take(4).filter_map(|r| {
        let workflow = r.get("name").and_then(|s| s.as_str()).unwrap_or("Workflow").to_string();
        let title = r.get("display_title").and_then(|s| s.as_str()).unwrap_or(&workflow).to_string();
        let status = r.get("status").and_then(|s| s.as_str()).unwrap_or("completed").to_string();
        let conclusion = r.get("conclusion").and_then(|s| s.as_str()).unwrap_or("").to_string();
        let html_url = r.get("html_url").and_then(|s| s.as_str()).unwrap_or("").to_string();
        let elapsed_s = r.get("run_started_at")
            .or_else(|| r.get("created_at"))
            .and_then(|s| s.as_str())
            .and_then(|iso| DateTime::parse_from_rfc3339(iso).ok())
            .map(|dt| (now_unix - dt.timestamp()).max(0));
        Some(CiRunStatus { repo: repo.to_string(), workflow, title, status, conclusion, elapsed_s, html_url })
    }).collect()
}

type CacheMap = HashMap<String, (Option<String>, Vec<CiRunStatus>)>;

fn cache() -> &'static Mutex<CacheMap> {
    static C: OnceLock<Mutex<CacheMap>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// Fetches latest workflow runs across configured `repos` using ETag conditional GETs.
pub fn fetch_repos(repos: &[String], token: &str) -> CiSnapshot {
    if repos.is_empty() {
        return CiSnapshot::default();
    }
    let Ok(net) = Net::new() else {
        return CiSnapshot { error: Some("Network unavailable".into()), ..Default::default() };
    };
    let mut out = CiSnapshot::default();
    let now_s = crate::dev::toolbox::now_unix_secs();
    let tok = (!token.trim().is_empty()).then_some(token.trim());
    for raw in repos {
        let repo = raw.trim().trim_matches('/');
        if !repo.contains('/') { continue; }
        let cached = cache().lock().ok().and_then(|g| g.get(repo).cloned());
        let etag = cached.as_ref().and_then(|(e, _)| e.clone());
        let url = format!("https://api.github.com/repos/{repo}/actions/runs?per_page=4");
        match net.json_conditional(&url, etag.as_deref(), tok) {
            Ok((304, _, _)) => {
                if let Some((_, runs)) = cached {
                    out.runs.extend(runs);
                }
            }
            Ok((200, next_etag, Some(json))) => {
                let runs = parse_github_runs(repo, &json, now_s);
                if let Ok(mut g) = cache().lock() {
                    g.insert(repo.to_string(), (next_etag.or(etag), runs.clone()));
                }
                out.runs.extend(runs);
            }
            Ok((403 | 429, _, _)) => {
                out.error = Some("GitHub API rate limit (add optional token in [dev])".into());
                if let Some((_, runs)) = cached { out.runs.extend(runs); }
            }
            Ok((code, _, _)) => {
                out.error = Some(format!("GitHub HTTP {code} for {repo}"));
            }
            Err(_) => {
                out.error = Some("GitHub unreachable".into());
                if let Some((_, runs)) = cached { out.runs.extend(runs); }
            }
        }
    }
    out
}

pub fn open_url(url: &str) {
    if url.starts_with("https://") {
        crate::controls::system::open(url);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_active_and_completed_github_workflow_runs() {
        let sample: serde_json::Value = serde_json::from_str(r#"{
            "workflow_runs": [
                {"name":"Release","display_title":"v1.3.4","status":"in_progress","conclusion":null,"run_started_at":"2026-12-21T10:00:00Z","html_url":"https://github.com/a/b/actions/runs/1"},
                {"name":"CI","display_title":"fix","status":"completed","conclusion":"success","run_started_at":"2026-12-21T09:50:00Z","html_url":"https://github.com/a/b/actions/runs/2"}
            ]
        }"#).unwrap();
        let now = DateTime::parse_from_rfc3339("2026-12-21T10:01:20Z").unwrap().timestamp();
        let runs = parse_github_runs("sandyddeveloper/Valtro", &sample, now);
        assert_eq!(runs.len(), 2);
        assert!(runs[0].is_building());
        assert_eq!(runs[0].summary(), "Valtro: Building 1m20s");
        assert_eq!(runs[1].summary(), "✓ Valtro · CI (success)");
    }
}
