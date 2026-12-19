//! Reed-Solomon GF(256) polynomial and block-interleaving helpers for QR encoding.

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut r = 0u8;
    for _ in 0..8 {
        if (b & 1) != 0 {
            r ^= a;
        }
        let hi = (a & 0x80) != 0;
        a <<= 1;
        if hi {
            a ^= 0x1D;
        }
        b >>= 1;
    }
    r
}

fn rs_poly(degree: usize) -> Vec<u8> {
    let mut p = vec![1u8];
    let mut root = 1u8;
    for _ in 0..degree {
        let mut next = vec![0u8; p.len() + 1];
        for (i, &c) in p.iter().enumerate() {
            next[i] ^= c;
            next[i + 1] ^= gf_mul(c, root);
        }
        p = next;
        root = gf_mul(root, 2);
    }
    p
}

fn rs_ecc(data: &[u8], ecc_len: usize) -> Vec<u8> {
    let poly = rs_poly(ecc_len);
    let mut rem = vec![0u8; ecc_len];
    for &b in data {
        let factor = b ^ rem[0];
        rem.copy_within(1.., 0);
        rem[ecc_len - 1] = 0;
        for (dst, &g) in rem.iter_mut().zip(&poly[1..]) {
            *dst ^= gf_mul(g, factor);
        }
    }
    rem
}

pub(super) fn interleave_ecc(data: &[u8], ecc_per_blk: usize, blocks: usize) -> Vec<u8> {
    let base = data.len() / blocks;
    let extra = data.len() % blocks;
    let mut slices = Vec::with_capacity(blocks);
    let mut eccs = Vec::with_capacity(blocks);
    let mut off = 0;
    for i in 0..blocks {
        let len = base + usize::from(i >= blocks - extra);
        slices.push(&data[off..off + len]);
        eccs.push(rs_ecc(&data[off..off + len], ecc_per_blk));
        off += len;
    }
    let max_d = slices.iter().map(|s| s.len()).max().unwrap_or(0);
    let mut out = Vec::new();
    for i in 0..max_d {
        for s in &slices {
            if let Some(&b) = s.get(i) {
                out.push(b);
            }
        }
    }
    for i in 0..ecc_per_blk {
        for e in &eccs {
            out.push(e[i]);
        }
    }
    out
}
