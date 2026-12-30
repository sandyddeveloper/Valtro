//! macOS Markets ticker (Gold, Silver, Sensex, Nifty 50, USD/INR).

#[derive(Clone, Debug, PartialEq)]
pub struct Quote {
    pub label: String,
    pub price: String,
    pub change_pct: f32,
}

pub const SYMBOLS: &[(&str, &str)] = &[
    ("Gold", "GC=F"),
    ("Silver", "SI=F"),
    ("Sensex", "%5EBSESN"),
    ("Nifty 50", "%5ENSEI"),
    ("USD/INR", "INR=X"),
];

pub fn parse_yahoo_chart(label: &str, json: &str) -> Option<Quote> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let meta = v.get("chart")?.get("result")?.get(0)?.get("meta")?;
    let price = meta.get("regularMarketPrice")?.as_f64()?;
    let prev = meta.get("chartPreviousClose").and_then(|p| p.as_f64()).unwrap_or(price);
    let change_pct = if prev > 0.0 { ((price - prev) / prev * 100.0) as f32 } else { 0.0 };
    Some(Quote {
        label: label.to_string(),
        price: format!("{price:.2}"),
        change_pct,
    })
}

#[cfg(target_os = "macos")]
pub fn fetch_quotes() -> Vec<Quote> {
    let mut out = Vec::new();
    for (label, sym) in SYMBOLS {
        let url = format!("https://query1.finance.yahoo.com/v8/finance/chart/{sym}?range=1d&interval=1d");
        if let Ok(res) = std::process::Command::new("curl")
            .args(["-fsSL", "--max-time", "4", "-A", "Mozilla/5.0", &url])
            .output()
            && let Some(q) = parse_yahoo_chart(label, &String::from_utf8_lossy(&res.stdout))
        {
            out.push(q);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_yahoo_finance_quote() {
        let j = r#"{"chart":{"result":[{"meta":{"regularMarketPrice":2650.5,"chartPreviousClose":2600.0}}]}}"#;
        let q = parse_yahoo_chart("Gold", j).unwrap();
        assert_eq!(q.price, "2650.50");
        assert!((q.change_pct - 1.9423).abs() < 0.01);
    }
}
