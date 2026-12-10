//! Pure-Rust Zlib/Deflate codec (`flate2` `miniz_oxide` backend) for Minecraft chunk & packet compression.
//!
//! Enforces strict output-capacity and 16 MiB zip-bomb bounds on every FFI call.

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use std::io::{Read, Write};

/// Hard maximum decompressed output size (16 MiB) preventing zip-bomb DoS packets.
pub const MAX_DECOMPRESS_BYTES: usize = 16 * 1024 * 1024;

/// Compress `src` into caller-provided `dst` using standard RFC 1950 Zlib framing.
/// Returns `Some(written_bytes)` or `None` if `dst` is too small or encoding fails.
pub fn zlib_compress(src: &[u8], dst: &mut [u8], level: u32) -> Option<usize> {
    if src.is_empty() || dst.is_empty() {
        return None;
    }
    let lvl = Compression::new(level.min(9));
    let mut encoder = ZlibEncoder::new(Vec::with_capacity(dst.len().min(src.len() + 64)), lvl);
    encoder.write_all(src).ok()?;
    let out = encoder.finish().ok()?;
    if out.len() > dst.len() {
        return None;
    }
    dst[..out.len()].copy_from_slice(&out);
    Some(out.len())
}

/// Decompress RFC 1950 Zlib `src` into caller-provided `dst`, rejecting truncated or oversized streams.
pub fn zlib_decompress(src: &[u8], dst: &mut [u8]) -> Option<usize> {
    if src.is_empty() || dst.is_empty() {
        return None;
    }
    let cap = dst.len().min(MAX_DECOMPRESS_BYTES);
    let decoder = ZlibDecoder::new(src);
    let mut limited = decoder.take((cap + 1) as u64);
    let mut written = 0usize;
    let mut scratch = [0u8; 4096];
    loop {
        let n = limited.read(&mut scratch).ok()?;
        if n == 0 {
            break;
        }
        if written + n > cap {
            return None;
        }
        dst[written..written + n].copy_from_slice(&scratch[..n]);
        written += n;
    }
    Some(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zlib_roundtrip_and_bounds_safety() {
        let mut payload = Vec::with_capacity(8192);
        for i in 0..8192 {
            payload.push(((i / 16) & 255) as u8);
        }
        let mut compressed = vec![0u8; 8192];
        let c_len = zlib_compress(&payload, &mut compressed, 4).unwrap();
        assert!(c_len < payload.len() / 4);

        let mut restored = vec![0u8; payload.len()];
        let d_len = zlib_decompress(&compressed[..c_len], &mut restored).unwrap();
        assert_eq!(d_len, payload.len());
        assert_eq!(restored, payload);

        // Output buffer too small must safely return None
        let mut tiny = [0u8; 32];
        assert!(zlib_decompress(&compressed[..c_len], &mut tiny).is_none());
        // Corrupt stream must safely return None
        assert!(zlib_decompress(&[0xDE, 0xAD, 0xBE, 0xEF], &mut restored).is_none());
    }
}
