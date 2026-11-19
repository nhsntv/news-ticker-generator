//! Stress tests (run with `cargo test --release -- --ignored stress`).

use ntg_core::model::*;
use ntg_core::presets;
use ntg_render::{FrameOptions, Renderer};
use std::time::Instant;

fn renderer() -> Renderer {
    Renderer::new(ntg_fonts::FontLibrary::bundled_only())
}

fn single(cfg: &str) -> Project {
    let mut p = presets::ntv_project();
    p.rundown = Rundown {
        segments: vec![Segment { config: cfg.into(), duration: 1e5, note: String::new() }],
        intro: false,
        outro: false,
    };
    p
}

#[test]
#[ignore]
fn stress_ten_thousand_crawl_items() {
    let mut p = single("general");
    p.configs[0].crawl.items =
        (0..10_000).map(|i| format!("Crawl item number {i} with some words")).collect::<Vec<_>>().join("\n");
    let mut r = renderer();
    let start = Instant::now();
    for i in 0..30 {
        r.render(&p, 1000.0 + i as f64, &FrameOptions::export(1920, 1080, None));
    }
    // After the first frame shapes everything, frames must stay fast.
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
}

#[test]
#[ignore]
fn stress_megabyte_headline_and_wide_scripts() {
    let mut p = single("general");
    let mut q = String::from("Tab | ");
    while q.len() < 1_000_000 {
        q.push_str("WORD שלום مرحبا 你好 🎉 ");
    }
    p.configs[0].queue = q;
    p.configs[0].bug.info = "x".repeat(100_000);
    let mut r = renderer();
    let pm = r.render(&p, 5.0, &FrameOptions::export(1280, 720, None));
    assert_eq!(pm.width(), 1280);
}

#[test]
#[ignore]
fn stress_8k_frame() {
    let p = single("on-location");
    let mut r = renderer();
    let pm = r.render(&p, 5.0, &FrameOptions::export(7680, 4320, None));
    assert_eq!((pm.width(), pm.height()), (7680, 4320));
    assert!(pm.data().chunks_exact(4).any(|px| px[3] == 255));
}

#[test]
#[ignore]
fn stress_extreme_theme_values() {
    let mut r = renderer();
    let base = presets::ntv_project();
    let tweaks: Vec<fn(&mut Project)> = vec![
        |p| p.theme.layout.scale = 20.0,
        |p| p.theme.layout.scale = 0.05,
        |p| p.theme.layout.radius = 500.0,
        |p| p.theme.layout.margin_x = 4000.0,
        |p| p.theme.layout.margin_x = -4000.0,
        |p| p.theme.header.headline.size = 1000.0,
        |p| p.theme.header.panel_min_height = 2000.0,
        |p| p.theme.bug.width = 4000.0,
        |p| p.theme.crawl.text.size = 1000.0,
        |p| p.theme.crawl.speed = 20_000.0,
        |p| p.theme.crawl.item_gap = 0.0,
        |p| p.theme.header.fit_steps_one.clear(),
        |p| p.theme.header.fit_steps_two.clear(),
        |p| p.theme.motion.apply_style(TransitionStyle::Cut),
    ];
    for (i, tw) in tweaks.iter().enumerate() {
        let mut p = base.clone();
        tw(&mut p);
        let p = Project::from_json(&p.to_json()).unwrap();
        for t in [0.0, 0.3, 5.0, 40.2, 99.0, 1e6] {
            for (w, h) in [(16, 16), (1920, 1080), (1080, 1920), (8192, 16)] {
                let _ = r.render(&p, t, &FrameOptions::export(w, h, None));
            }
        }
        eprintln!("tweak {i} ok");
    }
}

#[test]
#[ignore]
fn stress_render_spam_every_config_and_time() {
    let mut r = renderer();
    let base = presets::ntv_project();
    for c in &base.configs {
        let p = single(&c.id);
        for f in 0..300 {
            r.render(&p, f as f64 / 29.97, &FrameOptions::export(480, 270, None));
        }
    }
}
