//! Resolving packaged UWP app logo URIs and MRT scale variants.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};
use windows::Win32::Storage::Packaging::Appx::{GetPackagePathByFullName, GetPackagesByPackageFamily};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use super::resolve::{c_wide, expand_env};

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((h << 4) | l);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Resolves `ms-appdata:///local/...`, `roaming`, or `temp` to a local file path.
pub fn resolve_ms_appdata(uri: &str, local_app_data: &str, family: &str) -> Option<PathBuf> {
    if local_app_data.is_empty() || family.is_empty() {
        return None;
    }
    let lower = uri.to_ascii_lowercase();
    let rest = lower.strip_prefix("ms-appdata:///").map(|_| &uri["ms-appdata:///".len()..])?;
    let (bucket, rel) = rest.split_once('/')?;
    let folder = match bucket.to_ascii_lowercase().as_str() {
        "local" => "LocalState",
        "roaming" => "RoamingState",
        "temp" => "TempState",
        _ => return None,
    };
    let clean_rel = percent_decode(rel).replace('/', "\\");
    if !stays_inside(&clean_rel) {
        return None;
    }
    Some(PathBuf::from(local_app_data).join("Packages").join(family).join(folder).join(clean_rel))
}

/// Extracts the package-relative path from an `ms-appx:///...` or `ms-appx://<host>/...` URI.
pub fn ms_appx_rel(uri: &str) -> Option<String> {
    let lower = uri.to_ascii_lowercase();
    let rest = lower.strip_prefix("ms-appx://").map(|_| &uri["ms-appx://".len()..])?;
    let rel = if let Some(after) = rest.strip_prefix('/') { after } else { rest.split_once('/')?.1 };
    let clean = percent_decode(rel.trim_start_matches('/')).replace('/', "\\");
    stays_inside(&clean).then_some(clean)
}

/// Whether `rel`, put after a folder, names something in that folder.
pub(super) fn stays_inside(rel: &str) -> bool {
    !rel.is_empty() && !rel.contains("..") && !rel.contains(':') && !rel.starts_with('\\')
}

/// Generates MRT scale/targetsize asset candidates for a package image path.
pub fn scaled_asset_candidates(path: &Path) -> Vec<PathBuf> {
    let mut out = vec![path.to_path_buf()];
    let Some(parent) = path.parent() else { return out };
    let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else { return out };
    let Some(ext) = path.extension().and_then(|s| s.to_str()) else { return out };
    for suffix in ["scale-200", "scale-150", "scale-125", "scale-100", "scale-400", "targetsize-24", "targetsize-32", "targetsize-16"] {
        out.push(parent.join(format!("{stem}.{suffix}.{ext}")));
    }
    out
}

fn package_install_dir(family: &str) -> Option<PathBuf> {
    unsafe {
        let fam = HSTRING::from(family);
        let (mut count, mut buf_len) = (0u32, 0u32);
        if GetPackagesByPackageFamily(&fam, &mut count, None, &mut buf_len, None) != ERROR_INSUFFICIENT_BUFFER || count == 0 || buf_len == 0 {
            return None;
        }
        let mut ptrs = vec![PWSTR::null(); count as usize];
        let mut buf = vec![0u16; buf_len as usize];
        if GetPackagesByPackageFamily(&fam, &mut count, Some(ptrs.as_mut_ptr()), &mut buf_len, Some(PWSTR(buf.as_mut_ptr()))) != ERROR_SUCCESS
            || count == 0
        {
            return None;
        }
        let full = PCWSTR(ptrs[0].0);
        let mut plen = 0u32;
        if GetPackagePathByFullName(full, &mut plen, None) != ERROR_INSUFFICIENT_BUFFER || plen == 0 {
            return None;
        }
        let mut pbuf = vec![0u16; plen as usize];
        if GetPackagePathByFullName(full, &mut plen, Some(PWSTR(pbuf.as_mut_ptr()))) != ERROR_SUCCESS {
            return None;
        }
        let s = c_wide(&pbuf);
        (!s.is_empty()).then(|| PathBuf::from(s))
    }
}

pub(super) fn resolve_uwp_logo(uri: &str, aumid: &str) -> Option<String> {
    let trimmed = uri.trim();
    if trimmed.is_empty() {
        return None;
    }
    let family = aumid.split('!').next()?;
    let base = if trimmed.to_ascii_lowercase().starts_with("ms-appdata:") {
        let local = std::env::var("LOCALAPPDATA").ok()?;
        resolve_ms_appdata(trimmed, &local, family)?
    } else if trimmed.to_ascii_lowercase().starts_with("ms-appx:") {
        let rel = ms_appx_rel(trimmed)?;
        package_install_dir(family)?.join(rel)
    } else {
        PathBuf::from(expand_env(trimmed))
    };
    scaled_asset_candidates(&base).into_iter().find(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned())
}
