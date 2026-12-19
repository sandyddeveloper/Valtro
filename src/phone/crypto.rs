//! Cryptography for Phone LAN pairing & session security:
//! SHA-256, HMAC-SHA256, random tokens, and hardware-backed Windows CNG AES-256-GCM.

use std::ptr::null_mut;

use windows::Win32::Security::Cryptography::{
    BCRYPT_AES_ALGORITHM, BCRYPT_ALG_HANDLE, BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO,
    BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION, BCRYPT_CHAIN_MODE_GCM, BCRYPT_CHAINING_MODE,
    BCRYPT_FLAGS, BCRYPT_KEY_HANDLE, BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptCloseAlgorithmProvider,
    BCryptDecrypt, BCryptDestroyKey, BCryptEncrypt, BCryptGenRandom, BCryptGenerateSymmetricKey,
    BCryptOpenAlgorithmProvider, BCryptSetProperty,
};

pub const NONCE_LEN: usize = 12;
pub const TAG_LEN: usize = 16;

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// Streaming FIPS 180-4 SHA-256 hasher.
#[derive(Clone)]
pub struct Sha256 {
    state: [u32; 8],
    len: u64,
    buf: [u8; 64],
    pos: usize,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    pub fn new() -> Self {
        Self {
            state: [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19],
            len: 0,
            buf: [0; 64],
            pos: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.len = self.len.wrapping_add(data.len() as u64);
        while !data.is_empty() {
            let take = (64 - self.pos).min(data.len());
            self.buf[self.pos..self.pos + take].copy_from_slice(&data[..take]);
            self.pos += take;
            data = &data[take..];
            if self.pos == 64 {
                let block = self.buf;
                self.compress(&block);
                self.pos = 0;
            }
        }
    }

    pub fn finish(mut self) -> [u8; 32] {
        let bit_len = self.len.wrapping_mul(8);
        self.update(&[0x80]);
        while self.pos != 56 {
            self.update(&[0x00]);
        }
        self.update(&bit_len.to_be_bytes());
        let mut out = [0u8; 32];
        for (i, w) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&w.to_be_bytes());
        }
        out
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(block[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g; g = f; f = e; e = d.wrapping_add(t1);
            d = c; c = b; b = a; a = t1.wrapping_add(t2);
        }
        let vars = [a, b, c, d, e, f, g, h];
        for (dst, v) in self.state.iter_mut().zip(vars) {
            *dst = dst.wrapping_add(v);
        }
    }
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(data);
    h.finish()
}

pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k_block = [0u8; 64];
    if key.len() > 64 {
        k_block[..32].copy_from_slice(&sha256(key));
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k_block[i];
        opad[i] ^= k_block[i];
    }
    let mut inner = Sha256::new();
    inner.update(&ipad);
    inner.update(msg);
    let inner_hash = inner.finish();
    let mut outer = Sha256::new();
    outer.update(&opad);
    outer.update(&inner_hash);
    outer.finish()
}

pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn random_bytes(out: &mut [u8]) -> Result<(), String> {
    let st = unsafe { BCryptGenRandom(None, out, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    st.ok().map_err(|e| format!("BCryptGenRandom failed: {e}"))
}

/// Derives a deterministic 6-digit visual pairing PIN shared by PC & phone.
pub fn confirmation_pin(secret: &[u8; 32], pc_id: &str, phone_id: &str) -> String {
    let mac = hmac_sha256(secret, format!("PIN:{pc_id}:{phone_id}").as_bytes());
    let num = u32::from_be_bytes([mac[0], mac[1], mac[2], mac[3]]) % 1_000_000;
    format!("{num:06}")
}

/// Windows CNG AES-256-GCM symmetric cipher matching Java AES/GCM & Swift CryptoKit.
pub struct AesGcm {
    alg: BCRYPT_ALG_HANDLE,
    key: BCRYPT_KEY_HANDLE,
}

impl AesGcm {
    pub fn new(raw_key: &[u8; 32]) -> Result<Self, String> {
        let mut alg = BCRYPT_ALG_HANDLE::default();
        let st = unsafe { BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_AES_ALGORITHM, None, Default::default()) };
        st.ok().map_err(|e| format!("BCryptOpenAlgorithmProvider: {e}"))?;
        let mode: Vec<u16> = unsafe { BCRYPT_CHAIN_MODE_GCM.as_wide() }.iter().copied().chain([0]).collect();
        let mode_bytes = unsafe { std::slice::from_raw_parts(mode.as_ptr().cast::<u8>(), mode.len() * 2) };
        let st = unsafe { BCryptSetProperty(alg.into(), BCRYPT_CHAINING_MODE, mode_bytes, 0) };
        if let Err(e) = st.ok() {
            unsafe { let _ = BCryptCloseAlgorithmProvider(alg, 0); }
            return Err(format!("BCryptSetProperty GCM: {e}"));
        }
        let mut key = BCRYPT_KEY_HANDLE::default();
        let st = unsafe { BCryptGenerateSymmetricKey(alg, &mut key, None, raw_key, 0) };
        if let Err(e) = st.ok() {
            unsafe { let _ = BCryptCloseAlgorithmProvider(alg, 0); }
            return Err(format!("BCryptGenerateSymmetricKey: {e}"));
        }
        Ok(Self { alg, key })
    }

    pub fn seal(&self, nonce: &[u8; NONCE_LEN], plaintext: &[u8], aad: &[u8]) -> Result<Vec<u8>, String> {
        let mut tag = [0u8; TAG_LEN];
        let mut info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
            dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
            pbNonce: nonce.as_ptr().cast_mut(),
            cbNonce: NONCE_LEN as u32,
            pbAuthData: if aad.is_empty() { null_mut() } else { aad.as_ptr().cast_mut() },
            cbAuthData: aad.len() as u32,
            pbTag: tag.as_mut_ptr(),
            cbTag: TAG_LEN as u32,
            ..Default::default()
        };
        let mut out = vec![0u8; plaintext.len()];
        let mut written = 0u32;
        let st = unsafe {
            BCryptEncrypt(
                self.key,
                Some(plaintext),
                Some((&mut info as *mut BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO).cast()),
                None,
                Some(&mut out),
                &mut written,
                BCRYPT_FLAGS(0),
            )
        };
        st.ok().map_err(|e| format!("BCryptEncrypt: {e}"))?;
        out.truncate(written as usize);
        out.extend_from_slice(&tag);
        Ok(out)
    }

    pub fn open(&self, nonce: &[u8; NONCE_LEN], ct_and_tag: &[u8], aad: &[u8]) -> Result<Vec<u8>, String> {
        if ct_and_tag.len() < TAG_LEN {
            return Err("truncated GCM frame".into());
        }
        let (ct, tag_slice) = ct_and_tag.split_at(ct_and_tag.len() - TAG_LEN);
        let mut tag = [0u8; TAG_LEN];
        tag.copy_from_slice(tag_slice);
        let mut info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
            dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
            pbNonce: nonce.as_ptr().cast_mut(),
            cbNonce: NONCE_LEN as u32,
            pbAuthData: if aad.is_empty() { null_mut() } else { aad.as_ptr().cast_mut() },
            cbAuthData: aad.len() as u32,
            pbTag: tag.as_mut_ptr(),
            cbTag: TAG_LEN as u32,
            ..Default::default()
        };
        let mut plain = vec![0u8; ct.len()];
        let mut written = 0u32;
        let st = unsafe {
            BCryptDecrypt(
                self.key,
                Some(ct),
                Some((&mut info as *mut BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO).cast()),
                None,
                Some(&mut plain),
                &mut written,
                BCRYPT_FLAGS(0),
            )
        };
        st.ok().map_err(|e| format!("BCryptDecrypt: {e}"))?;
        plain.truncate(written as usize);
        Ok(plain)
    }
}

impl Drop for AesGcm {
    fn drop(&mut self) {
        unsafe {
            let _ = BCryptDestroyKey(self.key);
            let _ = BCryptCloseAlgorithmProvider(self.alg, 0);
        }
    }
}

pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0F) as usize] as char);
    }
    s
}

pub fn hex_decode(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let b = s.as_bytes();
    for pair in b.chunks_exact(2) {
        let hi = (pair[0] as char).to_digit(16)? as u8;
        let lo = (pair[1] as char).to_digit(16)? as u8;
        out.push((hi << 4) | lo);
    }
    Some(out)
}
