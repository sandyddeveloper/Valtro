//! Keyless real-time Indian & global Markets watch (Gold, Silver, SENSEX, NIFTY 50, USD/INR).
//! Zero background traffic unless pinned/open; explicit Offline state when unreachable.

use crate::net::Net;

const TROY_OZ_GRAMS: f64 = 31.103_476_8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchKind {
    Fx,
    Crypto,
    Stock,
    Metal,
    Index,
    Sport,
}

#[derive(Clone, Debug, PartialEq)]
pub struct QuoteItem {
    pub symbol: String,
    pub value: String,
    pub delta_pct: Option<f64>,
    pub detail: String,
    pub kind: WatchKind,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MarketsSnapshot {
    pub quotes: Vec<QuoteItem>,
    pub scores: Vec<QuoteItem>,
    pub updated_at_ms: i64,
    pub error: Option<String>,
}

impl MarketsSnapshot {
    pub fn pill_summary(&self) -> Option<String> {
        if let Some(q) = self.quotes.first() {
            return match q.delta_pct {
                Some(d) => Some(format!("{} {} ({:+.1}%)", q.symbol, q.value, d)),
                None => Some(format!("{} {}", q.symbol, q.value)),
            };
        }
        self.scores.first().map(|s| format!("{} {}", s.symbol, s.value))
    }
}

pub fn fmt_grouped(v: f64, decimals: usize) -> String {
    let neg = v.is_sign_negative() && v != 0.0;
    let abs = v.abs();
    let s = format!("{abs:.decimals$}");
    let (int_part, frac_part) = s.split_once('.').unwrap_or((&s, ""));
    let bytes = int_part.as_bytes();
    let mut out = String::with_capacity(s.len() + 4);
    if neg { out.push('-'); }
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    if !frac_part.is_empty() {
        out.push('.');
        out.push_str(frac_part);
    }
    out
}

fn yahoo_query_symbol(raw: &str) -> (&'static str, &'static str, &'static str, WatchKind) {
    match raw.trim().to_ascii_uppercase().as_str() {
        "GOLD" | "XAU" | "GC=F" => ("GC=F", "Gold", "COMEX Spot", WatchKind::Metal),
        "SILVER" | "XAG" | "SI=F" => ("SI=F", "Silver", "COMEX Spot", WatchKind::Metal),
        "SENSEX" | "BSESN" | "^BSESN" => ("^BSESN", "SENSEX", "BSE India", WatchKind::Index),
        "NIFTY" | "NIFTY 50" | "NIFTY50" | "BIFTY 50" | "NSEI" | "^NSEI" => ("^NSEI", "NIFTY 50", "NSE India", WatchKind::Index),
        "BANKNIFTY" | "NIFTY BANK" | "^NSEBANK" => ("^NSEBANK", "NIFTY Bank", "NSE India", WatchKind::Index),
        "USD/INR" | "USDINR" | "INR=X" | "DR RATE" | "DOLLAR" => ("INR=X", "USD / INR", "Dollar rate", WatchKind::Fx),
        _ => ("", "", "", WatchKind::Stock),
    }
}

pub fn parse_fx_rate(base: &str, quote: &str, v: &serde_json::Value) -> Option<f64> {
    let _ = base;
    v.get("rates")?.get(&quote.to_ascii_uppercase())?.as_f64()
}

pub fn parse_fx(pair: &str, v: &serde_json::Value) -> Option<QuoteItem> {
    let (base, quote) = pair.split_once('/')?;
    let rate = parse_fx_rate(base, quote, v)?;
    let (bu, qu) = (base.trim().to_ascii_uppercase(), quote.trim().to_ascii_uppercase());
    let (sym, val, det) = if bu == "USD" && qu == "INR" {
        ("USD / INR".into(), format!("₹{}", fmt_grouped(rate, 2)), "Dollar rate".into())
    } else {
        (format!("{bu}/{qu}"), if rate >= 100.0 { format!("{rate:.2}") } else { format!("{rate:.4}") }, "FX".into())
    };
    Some(QuoteItem { symbol: sym, value: val, delta_pct: None, detail: det, kind: WatchKind::Fx })
}

pub fn parse_coinbase_stats(sym: &str, v: &serde_json::Value) -> Option<QuoteItem> {
    let last: f64 = v.get("last")?.as_str()?.parse().ok()?;
    let open: f64 = v.get("open").and_then(|o| o.as_str()).and_then(|s| s.parse().ok()).unwrap_or(last);
    let delta = if open > 0.0 { Some(((last - open) / open) * 100.0) } else { None };
    let val = if last >= 1000.0 { format!("${last:.0}") } else { format!("${last:.2}") };
    Some(QuoteItem { symbol: sym.to_ascii_uppercase(), value: val, delta_pct: delta, detail: "Crypto 24h".into(), kind: WatchKind::Crypto })
}

pub fn parse_yahoo_chart(sym: &str, v: &serde_json::Value) -> Option<QuoteItem> {
    parse_yahoo_with_inr(sym, v, None)
}

pub fn parse_yahoo_with_inr(sym: &str, v: &serde_json::Value, usd_inr: Option<f64>) -> Option<QuoteItem> {
    let meta = v.get("chart")?.get("result")?.as_array()?.first()?.get("meta")?;
    let price = meta.get("regularMarketPrice")?.as_f64()?;
    let prev = meta.get("chartPreviousClose").and_then(|p| p.as_f64()).unwrap_or(price);
    let delta = if prev > 0.0 { Some(((price - prev) / prev) * 100.0) } else { None };
    let currency = meta.get("currency").and_then(|c| c.as_str()).unwrap_or("USD");
    let inst = meta.get("instrumentType").and_then(|c| c.as_str()).unwrap_or("");
    let (_, label, sub, preset_kind) = yahoo_query_symbol(sym);

    if label == "Gold" {
        let usd = format!("${}/oz", fmt_grouped(price, 0));
        let (val, det) = match usd_inr {
            Some(fx) => (format!("₹{}/10g", fmt_grouped(price / TROY_OZ_GRAMS * 10.0 * fx, 0)), usd),
            None => (usd, "COMEX 24K".into()),
        };
        return Some(QuoteItem { symbol: "Gold".into(), value: val, delta_pct: delta, detail: det, kind: WatchKind::Metal });
    }
    if label == "Silver" {
        let usd = format!("${}/oz", fmt_grouped(price, 2));
        let (val, det) = match usd_inr {
            Some(fx) => (format!("₹{}/kg", fmt_grouped(price / TROY_OZ_GRAMS * 1000.0 * fx, 0)), usd),
            None => (usd, "COMEX Spot".into()),
        };
        return Some(QuoteItem { symbol: "Silver".into(), value: val, delta_pct: delta, detail: det, kind: WatchKind::Metal });
    }
    let display = if label.is_empty() { sym.to_ascii_uppercase() } else { label.into() };
    let kind = if inst == "INDEX" { WatchKind::Index } else { preset_kind };
    let val = if kind == WatchKind::Index {
        fmt_grouped(price, 2)
    } else if currency.eq_ignore_ascii_case("INR") {
        format!("₹{}", fmt_grouped(price, 2))
    } else {
        format!("${price:.2}")
    };
    let detail = if !sub.is_empty() { sub.into() } else if kind == WatchKind::Index { "Index".into() } else { "Stock".into() };
    Some(QuoteItem { symbol: display, value: val, delta_pct: delta, detail, kind })
}

pub fn parse_stooq_csv(sym: &str, csv: &str) -> Option<QuoteItem> {
    let row = csv.lines().find(|l| !l.trim().is_empty())?;
    let cols: Vec<&str> = row.split(',').collect();
    let close: f64 = cols.get(6)?.trim().parse().ok()?;
    let open: f64 = cols.get(3).and_then(|s| s.trim().parse().ok()).unwrap_or(close);
    let delta = if open > 0.0 { Some(((close - open) / open) * 100.0) } else { None };
    Some(QuoteItem { symbol: sym.to_ascii_uppercase(), value: format!("${close:.2}"), delta_pct: delta, detail: "Stock".into(), kind: WatchKind::Stock })
}

pub fn parse_espn_scoreboard(league: &str, v: &serde_json::Value) -> Vec<QuoteItem> {
    let mut out = Vec::new();
    let Some(events) = v.get("events").and_then(|e| e.as_array()) else { return out };
    let mut ranked: Vec<(u8, QuoteItem)> = Vec::new();
    for ev in events {
        let state = ev.get("status").and_then(|s| s.get("type")).and_then(|t| t.get("state")).and_then(|s| s.as_str()).unwrap_or("pre");
        let rank = match state { "in" => 0, "post" => 1, _ => 2 };
        let detail = ev.get("status").and_then(|s| s.get("type")).and_then(|t| t.get("shortDetail")).and_then(|s| s.as_str()).unwrap_or("").to_string();
        let Some(comp) = ev.get("competitions").and_then(|c| c.as_array()).and_then(|c| c.first()) else { continue };
        let Some(teams) = comp.get("competitors").and_then(|t| t.as_array()) else { continue };
        if teams.len() < 2 { continue; }
        let name = |t: &serde_json::Value| t.get("team").and_then(|tm| tm.get("abbreviation")).and_then(|s| s.as_str()).unwrap_or("?").to_string();
        let score = |t: &serde_json::Value| t.get("score").and_then(|s| s.as_str()).unwrap_or("0").to_string();
        let sym = format!("{} vs {}", name(&teams[0]), name(&teams[1]));
        let val = if state == "pre" { detail.clone() } else { format!("{} - {}", score(&teams[0]), score(&teams[1])) };
        ranked.push((rank, QuoteItem { symbol: sym, value: val, delta_pct: None, detail: if state == "pre" { league.to_ascii_uppercase() } else { detail }, kind: WatchKind::Sport }));
    }
    ranked.sort_by_key(|(r, _)| *r);
    for (_, q) in ranked.into_iter().take(4) { out.push(q); }
    out
}

fn espn_path(key: &str) -> Option<&'static str> {
    match key.trim().to_ascii_lowercase().as_str() {
        "nba" => Some("basketball/nba"),
        "nfl" => Some("football/nfl"),
        "mlb" => Some("baseball/mlb"),
        "nhl" => Some("hockey/nhl"),
        "eng.1" | "epl" => Some("soccer/eng.1"),
        "ucl" | "uefa.champions" => Some("soccer/uefa.champions"),
        _ => None,
    }
}

fn yahoo_url(sym: &str) -> String {
    let enc = sym.replace('^', "%5E");
    format!("https://query1.finance.yahoo.com/v8/finance/chart/{enc}?interval=1d&range=1d")
}

pub fn fetch_all(tickers: &[String], sports: &[String]) -> MarketsSnapshot {
    let Ok(net) = Net::new() else {
        return MarketsSnapshot { error: Some("Network client unavailable".into()), ..Default::default() };
    };
    let mut snap = MarketsSnapshot { updated_at_ms: crate::clipboard::panel::now_unix_ms(), ..Default::default() };
    let needs_inr = tickers.iter().any(|t| matches!(t.trim().to_ascii_uppercase().as_str(), "GOLD" | "XAU" | "GC=F" | "SILVER" | "XAG" | "SI=F" | "USD/INR" | "USDINR" | "DR RATE" | "DOLLAR"));
    let mut inr_yahoo = if needs_inr { net.json(&yahoo_url("INR=X")).ok().flatten() } else { None };
    let mut inr_rate = inr_yahoo.as_ref().and_then(|j| j.get("chart")?.get("result")?.as_array()?.first()?.get("meta")?.get("regularMarketPrice")?.as_f64());
    if needs_inr && inr_rate.is_none()
        && let Ok(Some(fx)) = net.json("https://open.er-api.com/v6/latest/USD")
    {
        inr_rate = parse_fx_rate("USD", "INR", &fx);
    }

    for raw in tickers {
        let t = raw.trim();
        if t.is_empty() { continue; }
        let (ys, _, _, _) = yahoo_query_symbol(t);
        if ys == "INR=X" {
            if let Some(j) = inr_yahoo.take().or_else(|| net.json(&yahoo_url("INR=X")).ok().flatten())
                && let Some(q) = parse_yahoo_with_inr(t, &j, inr_rate)
            {
                snap.quotes.push(q);
                continue;
            }
            if let Ok(Some(j)) = net.json("https://open.er-api.com/v6/latest/USD") && let Some(q) = parse_fx("USD/INR", &j) {
                snap.quotes.push(q);
            }
        } else if !ys.is_empty() {
            if let Ok(Some(j)) = net.json(&yahoo_url(ys)) && let Some(q) = parse_yahoo_with_inr(t, &j, inr_rate) {
                snap.quotes.push(q);
            }
        } else if let Some((base, _)) = t.split_once('/') {
            let url = format!("https://open.er-api.com/v6/latest/{}", base.trim().to_ascii_uppercase());
            if let Ok(Some(j)) = net.json(&url) && let Some(q) = parse_fx(t, &j) { snap.quotes.push(q); }
        } else if t.contains('-') {
            let url = format!("https://api.exchange.coinbase.com/products/{}/stats", t.to_ascii_uppercase());
            if let Ok(Some(j)) = net.json(&url) && let Some(q) = parse_coinbase_stats(t, &j) { snap.quotes.push(q); }
        } else {
            let sym = t.to_ascii_uppercase();
            if let Ok(Some(j)) = net.json(&yahoo_url(&sym)) && let Some(q) = parse_yahoo_with_inr(&sym, &j, inr_rate) {
                snap.quotes.push(q);
            } else {
                let surl = format!("https://stooq.com/q/l/?s={}.us&f=sd2t2ohlcvn&e=csv", sym.to_ascii_lowercase());
                if let Ok(Some(b)) = net.bytes(&surl) && let Ok(csv) = std::str::from_utf8(&b) && let Some(q) = parse_stooq_csv(&sym, csv) {
                    snap.quotes.push(q);
                }
            }
        }
    }
    for sp in sports {
        let Some(path) = espn_path(sp) else { continue };
        let url = format!("https://site.api.espn.com/apis/site/v2/sports/{path}/scoreboard");
        if let Ok(Some(j)) = net.json(&url) { snap.scores.extend(parse_espn_scoreboard(sp, &j)); }
    }
    if snap.quotes.is_empty() && snap.scores.is_empty() && (!tickers.is_empty() || !sports.is_empty()) {
        snap.error = Some("Feed offline or rate-limited".into());
    }
    snap
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fx_metal_indian_index_and_sport_parsers_extract_real_fields() {
        let fx: serde_json::Value = serde_json::from_str(r#"{"rates":{"INR":92.585}}"#).unwrap();
        let usd_inr = parse_fx("USD/INR", &fx).unwrap();
        assert_eq!(usd_inr.symbol, "USD / INR");
        assert_eq!(usd_inr.value, "₹92.58");

        let gold_j: serde_json::Value = serde_json::from_str(r#"{"chart":{"result":[{"meta":{"currency":"USD","instrumentType":"FUTURE","regularMarketPrice":3654.1,"chartPreviousClose":3677.9}}]}}"#).unwrap();
        let gold = parse_yahoo_with_inr("GOLD", &gold_j, Some(92.36)).unwrap();
        assert_eq!(gold.symbol, "Gold");
        assert!(gold.value.starts_with('₹') && gold.value.ends_with("/10g"), "{}", gold.value);
        assert_eq!(gold.detail, "$3,654/oz");

        let sensex_j: serde_json::Value = serde_json::from_str(r#"{"chart":{"result":[{"meta":{"currency":"INR","instrumentType":"INDEX","regularMarketPrice":83165.62,"chartPreviousClose":83654.4}}]}}"#).unwrap();
        let sensex = parse_yahoo_with_inr("SENSEX", &sensex_j, Some(92.36)).unwrap();
        assert_eq!(sensex.symbol, "SENSEX");
        assert_eq!(sensex.value, "83,165.62");

        let cb: serde_json::Value = serde_json::from_str(r#"{"open":"95000","last":"96900"}"#).unwrap();
        assert_eq!(parse_coinbase_stats("BTC-USD", &cb).unwrap().value, "$96900");
        let y: serde_json::Value = serde_json::from_str(r#"{"chart":{"result":[{"meta":{"regularMarketPrice":140.5,"chartPreviousClose":135.0}}]}}"#).unwrap();
        assert_eq!(parse_yahoo_chart("NVDA", &y).unwrap().value, "$140.50");
        assert_eq!(parse_stooq_csv("AAPL", "AAPL.US,20261221,160000,220,225,219,224.5,1000,Apple").unwrap().value, "$224.50");
        let sp: serde_json::Value = serde_json::from_str(r#"{"events":[{"status":{"type":{"state":"in","shortDetail":"Q4 2:10"}},"competitions":[{"competitors":[{"team":{"abbreviation":"LAL"},"score":"108"},{"team":{"abbreviation":"BOS"},"score":"102"}]}]}]}"#).unwrap();
        assert_eq!(parse_espn_scoreboard("nba", &sp)[0].value, "108 - 102");
    }
}
