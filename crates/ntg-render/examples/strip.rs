//! Renders a vertical strip of the lower third at several times.
//! Usage: strip <out.png> <config> <style:wipe|slide|fade> t1 t2 ...
use ntg_core::model::*;
use ntg_render::{FrameOptions, Renderer};
use resvg::tiny_skia::{Pixmap, PixmapPaint, Transform};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut p = ntg_core::presets::ntv_project();
    let style = match a[2].as_str() {
        "slide" => TransitionStyle::Slide,
        "fade" => TransitionStyle::Fade,
        _ => TransitionStyle::Wipe,
    };
    p.theme.motion.apply_style(style);
    if a[1] != "rundown" {
        p.rundown = Rundown {
            segments: vec![Segment { config: a[1].clone(), duration: 1000.0, note: String::new() }],
            intro: true,
            outro: false,
        };
    }
    let times: Vec<f64> = a[3..].iter().map(|s| s.parse().unwrap()).collect();
    let mut r = Renderer::new(ntg_fonts::FontLibrary::bundled_only());
    let (w, h, crop) = (1920u32, 1080u32, 280u32);
    let mut out = Pixmap::new(w / 2, crop / 2 * times.len() as u32).unwrap();
    for (i, t) in times.iter().enumerate() {
        let pm = r.render(&p, *t, &FrameOptions { width: w, height: h, preview: true, background: None });
        let mut half = Pixmap::new(w / 2, h / 2).unwrap();
        half.draw_pixmap(0, 0, pm.as_ref(), &PixmapPaint::default(), Transform::from_scale(0.5, 0.5), None);
        let row = (w / 2 * 4) as usize;
        let src_y = ((h - crop) / 2) as usize;
        for y in 0..(crop / 2) as usize {
            let d = (i * (crop as usize / 2) + y) * row;
            let s = (src_y + y) * row;
            out.data_mut()[d..d + row].copy_from_slice(&half.data()[s..s + row]);
        }
    }
    out.save_png(&a[0]).unwrap();
}
