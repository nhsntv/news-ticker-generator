//! Renders News Ticker Generator frames with tiny-skia.
//!
//! The same code path draws the editor preview and every exported frame, so
//! what you see is what you export. Output is premultiplied RGBA.

pub mod logo;
pub mod render;
pub mod text;

pub use render::{FrameOptions, Renderer};
pub use resvg::tiny_skia;

/// Converts a premultiplied pixmap to straight-alpha RGBA bytes.
pub fn to_straight_rgba(pm: &tiny_skia::Pixmap) -> Vec<u8> {
    let mut out = Vec::with_capacity(pm.data().len());
    to_straight_rgba_into(pm, &mut out);
    out
}

pub fn to_straight_rgba_into(pm: &tiny_skia::Pixmap, out: &mut Vec<u8>) {
    out.clear();
    out.reserve(pm.data().len());
    for px in pm.data().chunks_exact(4) {
        let a = px[3];
        if a == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            out.extend_from_slice(px);
        } else {
            let un = |c: u8| ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8;
            out.extend_from_slice(&[un(px[0]), un(px[1]), un(px[2]), a]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpremultiply() {
        let mut pm = tiny_skia::Pixmap::new(2, 1).unwrap();
        pm.data_mut().copy_from_slice(&[64, 0, 0, 128, 10, 20, 30, 255]);
        assert_eq!(to_straight_rgba(&pm), vec![128, 0, 0, 128, 10, 20, 30, 255]);
    }
}
