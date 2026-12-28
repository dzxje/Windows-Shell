//! A PNG of premultiplied BGRA pixels, stored without compression: only `--render` writes one.
use std::path::Path;

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (n, t) in table.iter_mut().enumerate() {
        *t = (0..8).fold(n as u32, |c, _| if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 });
    }
    !data.iter().fold(!0u32, |c, &b| table[((c ^ u32::from(b)) & 0xff) as usize] ^ (c >> 8))
}

fn adler32(data: &[u8]) -> u32 {
    let (a, b) = data.chunks(5000).fold((1u32, 0u32), |sum, chunk| {
        let (a, b) = chunk.iter().fold(sum, |(a, b), &x| (a + u32::from(x), b + a + u32::from(x)));
        (a % 65521, b % 65521)
    });
    b << 16 | a
}

/// A zlib stream of stored blocks.
fn stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut blocks = data.chunks(0xffff).peekable();
    while let Some(block) = blocks.next() {
        out.push(u8::from(blocks.peek().is_none()));
        let n = block.len() as u16;
        out.extend(n.to_le_bytes());
        out.extend((!n).to_le_bytes());
        out.extend_from_slice(block);
    }
    out.extend(adler32(data).to_be_bytes());
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let from = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[from..]);
    out.extend(crc.to_be_bytes());
}

fn encode(w: u32, h: u32, bgra: &[u8]) -> Vec<u8> {
    let mut lines = Vec::with_capacity(bgra.len() + h as usize);
    for row in bgra.chunks_exact(w as usize * 4) {
        lines.push(0);
        for p in row.as_chunks::<4>().0 {
            let a = u32::from(p[3]);
            let plain = |v: u8| (u32::from(v) * 255 + a / 2).checked_div(a).unwrap_or(0).min(255) as u8;
            lines.extend([plain(p[2]), plain(p[1]), plain(p[0]), p[3]]);
        }
    }
    let mut head = Vec::new();
    head.extend(w.to_be_bytes());
    head.extend(h.to_be_bytes());
    // Eight bits of red, green, blue and alpha.
    head.extend([8, 6, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &head);
    chunk(&mut out, b"IDAT", &stored(&lines));
    chunk(&mut out, b"IEND", &[]);
    out
}

pub fn write(path: &Path, w: u32, h: u32, bgra: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, encode(w, h, bgra))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums_and_the_shape_of_the_file() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
        let png = encode(1, 1, &[10, 20, 30, 255]);
        assert!(png.starts_with(b"\x89PNG") && png.ends_with(&[0xAE, 0x42, 0x60, 0x82]));
    }
}
