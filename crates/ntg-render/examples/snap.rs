//! Renders preview frames of every configuration to PNG files.
//! Usage: cargo run -p ntg-render --example snap -- <out-dir> [time-seconds]
use ntg_core::model::*;
use ntg_render::{FrameOptions, Renderer};

fn main() {
    let mut args = std::env::args().skip(1);
    let out = std::path::PathBuf::from(args.next().unwrap_or_else(|| "out".into()));
    let t: f64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(5.0);
    std::fs::create_dir_all(&out).unwrap();
    let mut r = Renderer::new(ntg_fonts::FontLibrary::bundled_only());
    let base = ntg_core::presets::ntv_project();
    for cfg in &base.configs {
        let mut p = base.clone();
        p.rundown = Rundown {
            segments: vec![Segment { config: cfg.id.clone(), duration: 1000.0, note: String::new() }],
            intro: false,
            outro: false,
        };
        let pm = r.render(&p, t, &FrameOptions { width: 1920, height: 1080, preview: true, background: None });
        pm.save_png(out.join(format!("{}.png", cfg.id))).unwrap();
    }
}
