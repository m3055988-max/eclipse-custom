//! Writers for Windows .cur (ICO container, type 2) and .ani (RIFF ACON).
//!
//! Images are stored PNG-compressed, which Windows supports for cursors
//! since Vista; this keeps each multi-size file a few kilobytes.

/// One image of a cursor: PNG bytes, size and hotspot in pixels.
pub struct CursorImage {
    pub png: Vec<u8>,
    pub size: u32,
    pub hotspot: (u16, u16),
}

/// Builds a .cur file with every size as a separate entry.
pub fn write_cur(images: &[CursorImage]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&2u16.to_le_bytes()); // type: cursor
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());

    let mut offset = 6 + 16 * images.len() as u32;
    for img in images {
        // 0 encodes 256 in the one-byte width/height fields.
        let dim = if img.size >= 256 { 0 } else { img.size as u8 };
        out.push(dim);
        out.push(dim);
        out.push(0); // color count
        out.push(0); // reserved
        out.extend_from_slice(&img.hotspot.0.to_le_bytes());
        out.extend_from_slice(&img.hotspot.1.to_le_bytes());
        out.extend_from_slice(&(img.png.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += img.png.len() as u32;
    }
    for img in images {
        out.extend_from_slice(&img.png);
    }
    out
}

fn chunk(out: &mut Vec<u8>, id: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(id);
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
}

/// Builds an animated .ani from frames (each a full .cur file).
/// `jiffies` is the display time per frame in 1/60 s.
pub fn write_ani(frames: &[Vec<u8>], jiffies: u32) -> Vec<u8> {
    let n = frames.len() as u32;
    let mut anih = Vec::with_capacity(36);
    for v in [36, n, n, 0, 0, 0, 0, jiffies, 1u32] {
        // cbSize, nFrames, nSteps, cx, cy, bitCount, planes, jifRate, flags (AF_ICON)
        anih.extend_from_slice(&v.to_le_bytes());
    }

    let mut list = Vec::new();
    list.extend_from_slice(b"fram");
    for frame in frames {
        chunk(&mut list, b"icon", frame);
    }

    let mut body = Vec::new();
    body.extend_from_slice(b"ACON");
    chunk(&mut body, b"anih", &anih);
    chunk(&mut body, b"LIST", &list);

    let mut out = Vec::new();
    chunk(&mut out, b"RIFF", &body);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(size: u32) -> CursorImage {
        CursorImage {
            png: vec![0x89, b'P', b'N', b'G', 1, 2, 3],
            size,
            hotspot: (3, 4),
        }
    }

    #[test]
    fn cur_header_and_directory() {
        let cur = write_cur(&[image(32), image(256)]);
        assert_eq!(&cur[0..6], &[0, 0, 2, 0, 2, 0]);
        // First entry: 32x32, hotspot (3,4), 7 bytes at offset 6 + 32.
        assert_eq!(cur[6], 32);
        assert_eq!(u16::from_le_bytes([cur[10], cur[11]]), 3);
        assert_eq!(u16::from_le_bytes([cur[12], cur[13]]), 4);
        assert_eq!(u32::from_le_bytes(cur[14..18].try_into().unwrap()), 7);
        assert_eq!(u32::from_le_bytes(cur[18..22].try_into().unwrap()), 38);
        // Second entry encodes 256 as 0 and follows the first image.
        assert_eq!(cur[22], 0);
        assert_eq!(u32::from_le_bytes(cur[34..38].try_into().unwrap()), 45);
        assert_eq!(cur.len(), 38 + 14);
    }

    #[test]
    fn ani_is_a_well_formed_riff() {
        let frame = write_cur(&[image(32)]);
        let ani = write_ani(&[frame.clone(), frame], 4);
        assert_eq!(&ani[0..4], b"RIFF");
        let len = u32::from_le_bytes(ani[4..8].try_into().unwrap()) as usize;
        assert_eq!(len + 8, ani.len() - (len % 2));
        assert_eq!(&ani[8..12], b"ACON");
        assert_eq!(&ani[12..16], b"anih");
        let frames = u32::from_le_bytes(ani[24..28].try_into().unwrap());
        assert_eq!(frames, 2);
    }
}
