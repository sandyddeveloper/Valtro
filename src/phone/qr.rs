//! Native pure-Rust QR Code (Model 2, Byte mode, ECC-L Versions 1..=8) renderer for phone pairing.

use super::qr_ecc::interleave_ecc;
use crate::config::Rgba;
use crate::layout::RectF;
use crate::ui::painter::Painter;

// Total codewords & ECC codewords per Version 1..=8 (Level L) for byte-mode pairing URIs up to 192 chars.
const DATA_CW: [usize; 8] = [19, 34, 55, 80, 108, 136, 156, 194];
const ECC_CW: [usize; 8] = [7, 10, 15, 20, 26, 18, 20, 24];
const BLOCKS: [usize; 8] = [1, 1, 1, 1, 1, 2, 2, 2];
const ALIGN_POS: [&[usize]; 8] = [&[], &[6, 18], &[6, 22], &[6, 26], &[6, 30], &[6, 34], &[6, 22, 38], &[6, 24, 42]];
const VER_BITS: [u32; 2] = [0x07C94, 0x085BC];

/// Encoded black-and-white QR matrix ready for crisp vector drawing in Direct2D.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QrMatrix {
    pub size: usize,
    pub modules: Vec<bool>,
}

impl QrMatrix {
    pub fn encode(data: &[u8]) -> Option<Self> {
        let ver = (1..=8).find(|&v| data.len() + 3 <= DATA_CW[v - 1])?;
        let mut bits = Vec::new();
        push_bits(&mut bits, 0b0100, 4);
        push_bits(&mut bits, data.len() as u32, 8);
        for &b in data {
            push_bits(&mut bits, b as u32, 8);
        }
        let cap_bits = DATA_CW[ver - 1] * 8;
        let pad_bits = 4.min(cap_bits.saturating_sub(bits.len()));
        push_bits(&mut bits, 0, pad_bits);
        while bits.len() % 8 != 0 {
            bits.push(false);
        }
        let mut cw = Vec::with_capacity(DATA_CW[ver - 1]);
        for chunk in bits.chunks(8) {
            cw.push(chunk.iter().fold(0u8, |a, &bit| (a << 1) | u8::from(bit)));
        }
        let mut pad = 0usize;
        while cw.len() < DATA_CW[ver - 1] {
            cw.push(if pad % 2 == 0 { 0xEC } else { 0x11 });
            pad += 1;
        }
        let codewords = interleave_ecc(&cw, ECC_CW[ver - 1], BLOCKS[ver - 1]);
        let size = 17 + 4 * ver;
        let mut reserved = vec![false; size * size];
        let mut grid = vec![false; size * size];
        place_patterns(ver, size, &mut grid, &mut reserved);
        place_data(size, &codewords, &mut grid, &reserved);

        let mut best_grid = grid.clone();
        let mut best_score = u32::MAX;
        for mask in 0..8 {
            let mut candidate = grid.clone();
            apply_mask(size, mask, &mut candidate, &reserved);
            write_format(size, mask, &mut candidate);
            let score = penalty(size, &candidate);
            if score < best_score {
                best_score = score;
                best_grid = candidate;
            }
        }
        Some(Self { size, modules: best_grid })
    }

    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        self.modules.get(y * self.size + x).copied().unwrap_or(false)
    }

    /// Renders this QR matrix centered inside `rect` with a standard 4-module quiet zone.
    pub fn draw(&self, p: &mut Painter, rect: RectF, ink: Rgba, paper: Rgba) {
        let side = rect.w.min(rect.h);
        let box_r = RectF { x: rect.x + (rect.w - side) / 2.0, y: rect.y + (rect.h - side) / 2.0, w: side, h: side };
        p.round_rect(box_r, 10.0, paper);
        let mod_px = side / (self.size + 8) as f32;
        let origin_x = box_r.x + mod_px * 4.0;
        let origin_y = box_r.y + mod_px * 4.0;
        for y in 0..self.size {
            for x in 0..self.size {
                if self.is_dark(x, y) {
                    p.round_rect(
                        RectF { x: origin_x + x as f32 * mod_px, y: origin_y + y as f32 * mod_px, w: mod_px + 0.3, h: mod_px + 0.3 },
                        0.0,
                        ink,
                    );
                }
            }
        }
    }

    /// Exports this QR matrix as a crisp self-contained SVG with a 4-module quiet zone.
    pub fn to_svg(&self) -> String {
        let total = self.size + 8;
        let mut d = String::new();
        for y in 0..self.size {
            for x in 0..self.size {
                if self.is_dark(x, y) {
                    use std::fmt::Write;
                    let _ = write!(d, "M{},{}h1v1h-1z", x + 4, y + 4);
                }
            }
        }
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {total} {total}\" shape-rendering=\"crispEdges\">\
             <rect width=\"{total}\" height=\"{total}\" fill=\"#ffffff\"/><path d=\"{d}\" fill=\"#0f172a\"/></svg>"
        )
    }
}

fn push_bits(out: &mut Vec<bool>, val: u32, count: usize) {
    for i in (0..count).rev() {
        out.push(((val >> i) & 1) != 0);
    }
}

fn put_mod(size: usize, grid: &mut [bool], res: &mut [bool], x: usize, y: usize, dark: bool) {
    if x < size && y < size {
        grid[y * size + x] = dark;
        res[y * size + x] = true;
    }
}

fn place_patterns(ver: usize, size: usize, grid: &mut [bool], res: &mut [bool]) {
    for (ox, oy) in [(0, 0), (size - 7, 0), (0, size - 7)] {
        for dy in -1isize..=7 {
            for dx in -1isize..=7 {
                let (px, py) = (ox as isize + dx, oy as isize + dy);
                if px < 0 || py < 0 || px >= size as isize || py >= size as isize {
                    continue;
                }
                let in_box = (0..7).contains(&dx) && (0..7).contains(&dy);
                let dark = in_box && (dx == 0 || dx == 6 || dy == 0 || dy == 6 || ((2..=4).contains(&dx) && (2..=4).contains(&dy)));
                put_mod(size, grid, res, px as usize, py as usize, dark);
            }
        }
    }
    let pos = ALIGN_POS[ver - 1];
    for &ay in pos {
        for &ax in pos {
            if res[ay * size + ax] {
                continue;
            }
            for dy in -2isize..=2 {
                for dx in -2isize..=2 {
                    let dark = dx.abs().max(dy.abs()) != 1;
                    put_mod(size, grid, res, (ax as isize + dx) as usize, (ay as isize + dy) as usize, dark);
                }
            }
        }
    }
    for i in 8..size - 8 {
        put_mod(size, grid, res, i, 6, i % 2 == 0);
        put_mod(size, grid, res, 6, i, i % 2 == 0);
    }
    put_mod(size, grid, res, 8, size - 8, true);
    for i in 0..9 {
        if i != 6 {
            res[8 * size + i] = true;
            res[i * size + 8] = true;
        }
    }
    for i in 0..8 {
        res[8 * size + (size - 1 - i)] = true;
        res[(size - 1 - i) * size + 8] = true;
    }
    if ver >= 7 {
        let v = VER_BITS[ver - 7];
        for i in 0..18 {
            let dark = ((v >> i) & 1) != 0;
            put_mod(size, grid, res, i / 3, size - 11 + (i % 3), dark);
            put_mod(size, grid, res, size - 11 + (i % 3), i / 3, dark);
        }
    }
}

fn place_data(size: usize, cw: &[u8], grid: &mut [bool], res: &[bool]) {
    let mut bit_idx = 0usize;
    let total_bits = cw.len() * 8;
    let mut right = size as isize - 1;
    let mut up = true;
    while right >= 0 {
        if right == 6 {
            right -= 1;
        }
        for step in 0..size {
            let y = if up { size - 1 - step } else { step };
            for dx in 0..2 {
                let x = (right - dx) as usize;
                if !res[y * size + x] {
                    let dark = bit_idx < total_bits && ((cw[bit_idx / 8] >> (7 - (bit_idx % 8))) & 1) != 0;
                    grid[y * size + x] = dark;
                    bit_idx += 1;
                }
            }
        }
        right -= 2;
        up = !up;
    }
}

fn apply_mask(size: usize, mask: usize, grid: &mut [bool], res: &[bool]) {
    for y in 0..size {
        for x in 0..size {
            if res[y * size + x] {
                continue;
            }
            let flip = match mask {
                0 => (x + y) % 2 == 0,
                1 => y % 2 == 0,
                2 => x % 3 == 0,
                3 => (x + y) % 3 == 0,
                4 => ((y / 2) + (x / 3)) % 2 == 0,
                5 => (x * y) % 2 + (x * y) % 3 == 0,
                6 => ((x * y) % 2 + (x * y) % 3) % 2 == 0,
                _ => ((x + y) % 2 + (x * y) % 3) % 2 == 0,
            };
            if flip {
                grid[y * size + x] ^= true;
            }
        }
    }
}

fn write_format(size: usize, mask: usize, grid: &mut [bool]) {
    let data = 0b01_000 | (mask as u32 & 7);
    let mut v = data << 10;
    for i in (0..=4).rev() {
        if (v & (1 << (i + 10))) != 0 {
            v ^= 0x537 << i;
        }
    }
    let fmt = ((data << 10) | v) ^ 0x5412;
    let bit = |i: usize| ((fmt >> i) & 1) != 0;
    for i in 0..6 {
        grid[8 * size + i] = bit(14 - i);
        grid[(5 - i) * size + 8] = bit(5 - i);
    }
    grid[8 * size + 7] = bit(8);
    grid[8 * size + 8] = bit(7);
    grid[7 * size + 8] = bit(6);
    for i in 0..7 {
        grid[(size - 1 - i) * size + 8] = bit(14 - i);
    }
    for i in 0..8 {
        grid[8 * size + (size - 8 + i)] = bit(7 - i);
    }
}

fn penalty(size: usize, grid: &[bool]) -> u32 {
    let mut score = 0u32;
    for y in 0..size {
        let (mut run_c, mut run_len) = (false, 0u32);
        for x in 0..size {
            let d = grid[y * size + x];
            if x == 0 || d != run_c {
                if run_len >= 5 { score += run_len - 2; }
                run_c = d;
                run_len = 1;
            } else {
                run_len += 1;
            }
        }
        if run_len >= 5 { score += run_len - 2; }
    }
    for x in 0..size {
        let (mut run_c, mut run_len) = (false, 0u32);
        for y in 0..size {
            let d = grid[y * size + x];
            if y == 0 || d != run_c {
                if run_len >= 5 { score += run_len - 2; }
                run_c = d;
                run_len = 1;
            } else {
                run_len += 1;
            }
        }
        if run_len >= 5 { score += run_len - 2; }
    }
    score
}
