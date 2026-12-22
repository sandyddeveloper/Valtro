//! Privacy-preserving WinRT HTTP client with bounded streaming and zero caching.

use windows::Foundation::Collections::IMap;
use windows::Foundation::Uri;
use windows::Storage::Streams::{DataReader, InputStreamOptions};
use windows::Web::Http::Filters::{
    HttpBaseProtocolFilter, HttpCacheReadBehavior, HttpCacheWriteBehavior, HttpCookieUsageBehavior,
};
use windows::Web::Http::{HttpClient, HttpCompletionOption, HttpMethod, HttpRequestMessage, HttpResponseMessage};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{HSTRING, Interface, Result};

use crate::log;

const USER_AGENT: &str = "Valtro";
const MAX_BYTES: u32 = 40 * 1024 * 1024;
const CHUNK_BYTES: u32 = 64 * 1024;

/// Encapsulates an isolated WinRT `HttpClient` configured with no cookies and no disk cache.
pub struct Net {
    client: HttpClient,
}

impl Net {
    /// Creates a new `Net` client ready for COM-initialized worker threads.
    pub fn new() -> Result<Self> {
        let filter = HttpBaseProtocolFilter::new()?;
        filter.SetAllowUI(false)?;
        // Avoid WinHTTP decompression issues on compressed Open-Meteo payloads.
        filter.SetAutomaticDecompression(false)?;
        filter.SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies)?;
        let cache = filter.CacheControl()?;
        cache.SetReadBehavior(HttpCacheReadBehavior::NoCache)?;
        cache.SetWriteBehavior(HttpCacheWriteBehavior::NoCache)?;
        let client = HttpClient::Create(&filter)?;
        client.DefaultRequestHeaders()?.UserAgent()?.TryParseAdd(&HSTRING::from(USER_AGENT))?;
        Ok(Self { client })
    }

    fn get(&self, url: &str, accept: Option<&str>) -> Result<Option<HttpResponseMessage>> {
        let uri = Uri::CreateUri(&HSTRING::from(url))?;
        let resp = if let Some(a) = accept {
            let req = HttpRequestMessage::Create(&HttpMethod::Get()?, &uri)?;
            let _ = req.Headers()?.Accept()?.TryParseAdd(&HSTRING::from(a));
            self.client.SendRequestAsync(&req)?.join()?
        } else {
            self.client.GetAsync(&uri)?.join()?
        };
        Ok(resp.IsSuccessStatusCode()?.then_some(resp))
    }

    /// Resolves redirects via HEAD (falling back to header-only GET) and returns the final URI.
    pub fn final_url(&self, url: &str) -> Result<Option<String>> {
        let uri = Uri::CreateUri(&HSTRING::from(url))?;
        let req = HttpRequestMessage::Create(&HttpMethod::Head()?, &uri)?;
        let resp = self.client.SendRequestWithOptionAsync(&req, HttpCompletionOption::ResponseHeadersRead)?.join()?;
        let resp = if resp.StatusCode()?.0 == 405 {
            self.client.GetWithOptionAsync(&uri, HttpCompletionOption::ResponseHeadersRead)?.join()?
        } else {
            resp
        };
        if !resp.IsSuccessStatusCode()? {
            return Ok(None);
        }
        Ok(Some(resp.RequestMessage()?.RequestUri()?.AbsoluteUri()?.to_string_lossy()))
    }

    /// Fetches and parses a JSON payload from `url`.
    pub fn json(&self, url: &str) -> Result<Option<serde_json::Value>> {
        self.json_with_accept(url, None)
    }

    /// Fetches JSON with optional `If-None-Match` ETag and Bearer token, returning `(status, new_etag, json)`.
    pub fn json_conditional(&self, url: &str, etag: Option<&str>, bearer: Option<&str>) -> Result<(u16, Option<String>, Option<serde_json::Value>)> {
        let uri = Uri::CreateUri(&HSTRING::from(url))?;
        let req = HttpRequestMessage::Create(&HttpMethod::Get()?, &uri)?;
        let hdrs = req.Headers()?;
        let _ = hdrs.Accept()?.TryParseAdd(&HSTRING::from("application/vnd.github+json"));
        if let Some(et) = etag.filter(|s| !s.is_empty()) {
            let _ = hdrs.TryAppendWithoutValidation(&HSTRING::from("If-None-Match"), &HSTRING::from(et));
        }
        if let Some(tok) = bearer.filter(|s| !s.is_empty()) {
            let _ = hdrs.TryAppendWithoutValidation(&HSTRING::from("Authorization"), &HSTRING::from(format!("Bearer {tok}")));
        }
        let resp = self.client.SendRequestAsync(&req)?.join()?;
        let code = resp.StatusCode()?.0 as u16;
        let next_tag = resp
            .Headers()?
            .cast::<IMap<HSTRING, HSTRING>>()
            .ok()
            .and_then(|m| m.Lookup(&HSTRING::from("ETag")).ok())
            .map(|s| s.to_string_lossy())
            .filter(|s| !s.is_empty());
        if !(200..300).contains(&code) {
            return Ok((code, next_tag, None));
        }
        let body = resp.Content()?.ReadAsStringAsync()?.join()?;
        Ok((code, next_tag, serde_json::from_str(&body.to_string_lossy()).ok()))
    }

    /// Fetches and parses a JSON payload with an optional `Accept` media type.
    pub fn json_with_accept(&self, url: &str, accept: Option<&str>) -> Result<Option<serde_json::Value>> {
        let Some(resp) = self.get(url, accept)? else { return Ok(None) };
        let body = resp.Content()?.ReadAsStringAsync()?.join()?;
        Ok(serde_json::from_str(&body.to_string_lossy()).ok())
    }

    /// Downloads up to 40 MiB of raw bytes from `url`.
    pub fn bytes(&self, url: &str) -> Result<Option<Vec<u8>>> {
        self.bytes_up_to(url, MAX_BYTES)
    }

    /// Downloads bytes from `url`, aborting early if content exceeds `limit` bytes.
    pub fn bytes_up_to(&self, url: &str, limit: u32) -> Result<Option<Vec<u8>>> {
        self.bytes_with_progress(url, limit, |_, _| {})
    }

    /// Downloads bytes from `url` up to `limit`, reporting `(received, total)` after each chunk.
    pub fn bytes_with_progress(&self, url: &str, limit: u32, mut on_progress: impl FnMut(u64, Option<u64>)) -> Result<Option<Vec<u8>>> {
        let uri = Uri::CreateUri(&HSTRING::from(url))?;
        let resp = self.client.GetWithOptionAsync(&uri, HttpCompletionOption::ResponseHeadersRead)?.join()?;
        if !resp.IsSuccessStatusCode()? {
            return Ok(None);
        }
        let declared = resp.Content()?.Headers()?.ContentLength().ok().and_then(|n| n.Value().ok());
        if declared.is_some_and(|n| n > u64::from(limit)) {
            return Ok(None);
        }
        let stream = resp.Content()?.ReadAsInputStreamAsync()?.join()?;
        let reader = DataReader::CreateDataReader(&stream)?;
        reader.SetInputStreamOptions(InputStreamOptions::Partial)?;
        read_capped(
            || {
                let n = reader.LoadAsync(CHUNK_BYTES)?.join()?;
                let mut piece = vec![0u8; n as usize];
                reader.ReadBytes(&mut piece)?;
                Ok(piece)
            },
            limit,
            |done| on_progress(done, declared),
        )
    }
}

fn read_capped(mut next: impl FnMut() -> Result<Vec<u8>>, limit: u32, mut on_chunk: impl FnMut(u64)) -> Result<Option<Vec<u8>>> {
    let mut out = Vec::new();
    loop {
        let piece = next()?;
        if piece.is_empty() {
            return Ok(Some(out));
        }
        out.extend_from_slice(&piece);
        if out.len() > limit as usize {
            return Ok(None);
        }
        on_chunk(out.len() as u64);
    }
}

/// Spawns a named background worker thread with multithreaded COM initialized.
pub fn spawn(name: &str, job: impl FnOnce() + Send + 'static) {
    let spawned = std::thread::Builder::new().name(name.into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        job();
    });
    if let Err(err) = spawned {
        log::debug(&format!("{name} thread failed: {err}"));
    }
}

/// Percent-encodes a string for URL query parameters.
pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_too_long_is_given_up_without_reading_the_rest() {
        let mut asked = 0;
        let got = read_capped(
            || {
                asked += 1;
                Ok(vec![7u8; 4])
            },
            10,
            |_| {},
        );
        assert_eq!(got.unwrap(), None);
        assert_eq!(asked, 3);
        let mut parts = vec![vec![1u8, 2], vec![3], vec![]].into_iter();
        assert_eq!(read_capped(|| Ok(parts.next().unwrap_or_default()), 3, |_| {}).unwrap(), Some(vec![1, 2, 3]));
    }

    #[test]
    fn query_values_are_percent_encoded() {
        assert_eq!(url_encode("AC/DC & Me ü"), "AC%2FDC%20%26%20Me%20%C3%BC");
        assert_eq!(url_encode("a-b_c.d~"), "a-b_c.d~");
    }
}
