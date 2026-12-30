//! Quick File Preview (`Spacebar` Quick Look) frosted-glass sheet for `AppsModal`.

use std::fs;
use std::path::{Path, PathBuf};

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

use super::render::{ModalHit, RADIUS};
use crate::config::{Rgba, Theme};
use crate::i18n::tr;
use crate::layout::RectF;
use crate::render::device::RenderDevice;
use crate::ui::painter::{Align, Painter, TextStyle};

pub struct QuickLook {
    pub path: PathBuf,
    pub is_dir: bool,
    pub name: String,
    pub meta: String,
    pub text: Option<String>,
    pub image: Option<ID2D1Bitmap1>,
    pub folder_items: Vec<(bool, String)>,
}

impl QuickLook {
    pub fn open(dev: &RenderDevice, path: &Path) -> Self {
        let is_dir = path.is_dir();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string_lossy().into_owned());
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        let mut folder_items = Vec::new();
        let meta = match fs::metadata(path) {
            Ok(m) if m.is_dir() => {
                let mut dirs = Vec::new();
                let mut files = Vec::new();
                if let Ok(rd) = fs::read_dir(path) {
                    for ent in rd.flatten() {
                        let fname = ent.file_name().to_string_lossy().into_owned();
                        if fname.starts_with('.') { continue; }
                        let d = ent.file_type().map(|t| t.is_dir()).unwrap_or(false);
                        if d { dirs.push((true, fname)); } else { files.push((false, fname)); }
                    }
                }
                let total = dirs.len() + files.len();
                dirs.sort_by_key(|(_, n)| n.to_lowercase());
                files.sort_by_key(|(_, n)| n.to_lowercase());
                folder_items.extend(dirs.into_iter().chain(files).take(8));
                format!("{}  ·  {} items", tr("Folder"), total)
            }
            Ok(m) => format!("{}  ·  {}", if ext.is_empty() { tr("File") } else { ext.as_str() }, short_size(m.len())),
            Err(_) => tr("File").into(),
        };
        let is_img = !is_dir && matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif");
        let is_txt = !is_dir && matches!(ext.as_str(), "txt" | "md" | "json" | "toml" | "yaml" | "yml" | "rs" | "py" | "js" | "jsx" | "ts" | "tsx" | "html" | "css" | "log" | "ini" | "cfg" | "csv");
        let image = if is_img { fs::read(path).ok().and_then(|bytes| crate::render::image::decode_art(dev, &bytes, 480).ok().map(|a| a.bitmap)) } else { None };
        let text = if is_txt { fs::read(path).ok().map(|b| String::from_utf8_lossy(&b[..b.len().min(2048)]).into_owned()) } else { None };
        Self { path: path.to_path_buf(), is_dir, name, meta, text, image, folder_items }
    }
}

fn short_size(b: u64) -> String {
    if b >= 1_048_576 { format!("{:.1} MB", b as f64 / 1_048_576.0) }
    else if b >= 1024 { format!("{:.1} KB", b as f64 / 1024.0) }
    else { format!("{b} B") }
}

pub fn paint_quick_look(p: &mut Painter, theme: &Theme, size: (f32, f32), ql: &QuickLook, hover: Option<&ModalHit>, hits: &mut Vec<(RectF, ModalHit)>) {
    p.round_rect(RectF { x: 0.0, y: 0.0, w: size.0, h: size.1 }, RADIUS, Rgba(0x06, 0x07, 0x0B, 0xCC));
    hits.push((RectF { x: 0.0, y: 0.0, w: size.0, h: size.1 }, ModalHit::QuickLookDismiss));

    let pad = 16.0;
    let has_rich = ql.image.is_some() || ql.text.is_some();
    let (w, h) = if has_rich {
        ((size.0 - 40.0).clamp(290.0, 460.0), (size.1 - 76.0).clamp(220.0, 310.0))
    } else if !ql.folder_items.is_empty() {
        let rows = ql.folder_items.len().div_ceil(2) as f32;
        ((size.0 - 64.0).clamp(290.0, 400.0), (118.0 + rows * 28.0).min(size.1 - 72.0))
    } else {
        ((size.0 - 80.0).clamp(270.0, 340.0), 144.0)
    };
    let x = (size.0 - w) * 0.5;
    let y = ((size.1 - h) * 0.52).max(40.0);
    let box_r = RectF { x, y, w, h };

    p.round_rect(box_r, 14.0, Rgba(theme.tint.0, theme.tint.1, theme.tint.2, 0xFA));
    p.round_rect_stroke(box_r, 14.0, 1.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x26));
    p.sheen(box_r, 14.0, Rgba(0xFF, 0xFF, 0xFF, 0xFF), 0x10);
    hits.push((box_r, ModalHit::QuickLookSheet));

    p.icon(if ql.is_dir { '\u{E8B7}' } else { '\u{E8A5}' }, RectF { x: x + pad, y: y + 12.0, w: 18.0, h: 20.0 }, 14.0, theme.accent);
    p.text(&ql.name, RectF { x: x + pad + 24.0, y: y + 11.0, w: w - pad * 2.0 - 56.0, h: 18.0 }, &TextStyle { size: 13.0, weight: 600, color: theme.text, ..TextStyle::default() });
    p.text(&ql.meta, RectF { x: x + pad + 24.0, y: y + 29.0, w: w - pad * 2.0 - 56.0, h: 14.0 }, &TextStyle { size: 10.5, color: theme.subtext, ..TextStyle::default() });

    let close_r = RectF { x: x + w - pad - 26.0, y: y + 12.0, w: 26.0, h: 26.0 };
    let close_hov = matches!(hover, Some(ModalHit::QuickLookClose));
    p.round_rect(close_r, 7.0, Rgba(theme.text.0, theme.text.1, theme.text.2, if close_hov { 0x24 } else { 0x10 }));
    p.icon('\u{E711}', close_r, 10.0, if close_hov { theme.text } else { theme.subtext });
    hits.push((close_r, ModalHit::QuickLookClose));

    let body = RectF { x: x + pad, y: y + 52.0, w: w - 2.0 * pad, h: h - 104.0 };
    if has_rich {
        p.round_rect(body, 10.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x08));
        p.round_rect_stroke(body, 10.0, 1.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x14));
        if let Some(bmp) = &ql.image {
            p.image(bmp, RectF { x: body.x + 8.0, y: body.y + 8.0, w: body.w - 16.0, h: body.h - 16.0 }, 8.0);
        } else if let Some(txt) = &ql.text {
            p.text(txt, RectF { x: body.x + 10.0, y: body.y + 8.0, w: body.w - 20.0, h: body.h - 16.0 }, &TextStyle { size: 11.0, mono: true, ellipsis: false, color: theme.text, ..TextStyle::default() });
        }
    } else if !ql.folder_items.is_empty() {
        let col_w = (body.w - 6.0) * 0.5;
        for (i, (dir, item)) in ql.folder_items.iter().enumerate() {
            let (r_idx, c_idx) = (i / 2, i % 2);
            let rr = RectF { x: body.x + c_idx as f32 * (col_w + 6.0), y: body.y + r_idx as f32 * 28.0, w: col_w, h: 24.0 };
            p.round_rect(rr, 6.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x0A));
            p.icon(if *dir { '\u{E8B7}' } else { '\u{E8A5}' }, RectF { x: rr.x + 7.0, y: rr.y, w: 14.0, h: rr.h }, 11.0, if *dir { theme.accent } else { theme.subtext });
            p.text(item, RectF { x: rr.x + 25.0, y: rr.y, w: rr.w - 30.0, h: rr.h }, &TextStyle { size: 11.0, color: theme.text, ..TextStyle::default() });
        }
    } else {
        p.text(tr("Press Open or Open with to launch"), body, &TextStyle { size: 11.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
    }

    let btn_y = y + h - 42.0;
    let btn_w = (w - 2.0 * pad - 8.0) * 0.5;
    let (open_r, ow_r) = (RectF { x: x + pad, y: btn_y, w: btn_w, h: 30.0 }, RectF { x: x + pad + btn_w + 8.0, y: btn_y, w: btn_w, h: 30.0 });
    let (open_hov, ow_hov) = (matches!(hover, Some(ModalHit::QuickLookOpen)), matches!(hover, Some(ModalHit::QuickLookOpenWith)));
    p.round_rect(open_r, 8.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, if open_hov { 0x3A } else { 0x22 }));
    p.text(tr("Open"), open_r, &TextStyle { size: 12.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
    p.round_rect(ow_r, 8.0, Rgba(theme.text.0, theme.text.1, theme.text.2, if ow_hov { 0x20 } else { 0x10 }));
    p.text(tr("Open with"), ow_r, &TextStyle { size: 12.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
    hits.push((open_r, ModalHit::QuickLookOpen));
    hits.push((ow_r, ModalHit::QuickLookOpenWith));
}
