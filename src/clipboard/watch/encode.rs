//! Pure clipboard format encoders and policy predicates.

pub const INTERNAL_FORMAT: &str = "PixelPerchInternal";
pub const PRIVATE_FORMATS: [&str; 2] = ["ExcludeClipboardContentFromMonitorProcessing", "Clipboard Viewer Ignore"];
const DIB_HEADER: usize = 40;
const BMP_FILE_HEADER: usize = 14;
const BI_BITFIELDS: u32 = 3;
const SAVES_ITS_PICTURES: [&str; 2] = ["snippingtool.exe", "screenclippinghost.exe"];
const NO_PASTE_CLASSES: [&str; 4] = ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"];

pub fn capture_decision(paused: bool, names: &[String], can_include: Option<u32>, keep_private: bool) -> Option<bool> {
    if paused || names.iter().any(|n| n == INTERNAL_FORMAT) {
        return None;
    }
    let private = can_include == Some(0) || names.iter().any(|n| PRIVATE_FORMATS.contains(&n.as_str()));
    (!private || keep_private).then_some(private)
}

pub fn keep_copy(owner: Option<&str>, picture: bool, skip: &[String]) -> bool {
    let Some(owner) = owner else { return true };
    !skip.iter().any(|s| s.eq_ignore_ascii_case(owner)) && !(picture && SAVES_ITS_PICTURES.contains(&owner))
}

pub fn should_paste(enabled: bool, class: Option<&str>, is_self: bool) -> bool {
    enabled && !is_self && class.is_some_and(|c| !NO_PASTE_CLASSES.contains(&c))
}

pub fn dropfiles_bytes(paths: &[String]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&20u32.to_le_bytes());
    b.extend_from_slice(&[0; 8]);
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&1u32.to_le_bytes());
    for p in paths {
        for u in p.encode_utf16().chain([0]) {
            b.extend_from_slice(&u.to_le_bytes());
        }
    }
    b.extend_from_slice(&[0, 0]);
    b
}

pub fn dib_from_bgra(w: u32, h: u32, bgra: &[u8]) -> Vec<u8> {
    let stride = w as usize * 4;
    let mut d = Vec::with_capacity(DIB_HEADER + stride * h as usize);
    d.extend_from_slice(&(DIB_HEADER as u32).to_le_bytes());
    d.extend_from_slice(&(w as i32).to_le_bytes());
    d.extend_from_slice(&(h as i32).to_le_bytes());
    d.extend_from_slice(&1u16.to_le_bytes());
    d.extend_from_slice(&32u16.to_le_bytes());
    d.extend_from_slice(&0u32.to_le_bytes());
    d.extend_from_slice(&((stride * h as usize) as u32).to_le_bytes());
    d.extend_from_slice(&[0; 16]);
    for row in bgra.chunks_exact(stride).rev() {
        d.extend_from_slice(row);
    }
    d
}

pub fn bmp_from_dib(dib: &[u8]) -> Option<Vec<u8>> {
    if dib.len() < DIB_HEADER {
        return None;
    }
    let u32_at = |at: usize| u32::from_le_bytes(dib[at..at + 4].try_into().unwrap_or_default());
    let header = u32_at(0) as usize;
    let bits = u16::from_le_bytes([dib[14], dib[15]]) as u32;
    let compression = u32_at(16);
    let used = u32_at(32);
    let palette = if used > 0 { used } else if bits <= 8 { 1 << bits } else { 0 } as usize * 4;
    let masks = if compression == BI_BITFIELDS && header == DIB_HEADER { 12 } else { 0 };
    let offset = BMP_FILE_HEADER + header + palette + masks;
    let total = BMP_FILE_HEADER + dib.len();
    let mut b = Vec::with_capacity(total);
    b.extend_from_slice(b"BM");
    b.extend_from_slice(&(total as u32).to_le_bytes());
    b.extend_from_slice(&[0; 4]);
    b.extend_from_slice(&(offset as u32).to_le_bytes());
    b.extend_from_slice(dib);
    Some(b)
}
