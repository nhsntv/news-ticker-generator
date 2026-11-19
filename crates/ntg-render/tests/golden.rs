//! Golden-image tests: render known frames and compare with approved PNGs.
//!
//! Regenerate after an intentional visual change with:
//!   UPDATE_GOLDEN=1 cargo test -p ntg-render --test golden
//! Failed comparisons write the actual frame and a diff to tests/output/.

use ntg_core::model::*;
use ntg_core::presets;
use ntg_render::{FrameOptions, Renderer, to_straight_rgba};
use std::path::PathBuf;

const W: u32 = 960;
const H: u32 = 540;

struct Case {
    name: &'static str,
    config: &'static str,
    style: TransitionStyle,
    t: f64,
    tweak: fn(&mut Project),
}

fn none(_: &mut Project) {}

fn cases() -> Vec<Case> {
    let c = |name, config, t| Case { name, config, style: TransitionStyle::Wipe, t, tweak: none };
    vec![
        c("general_hold", "general", 5.0),
        c("general_wipe_in", "general", 0.5),
        c("general_wipe_out", "general", 9.25),
        c("general_byline", "general", 2.0 * 10.2 + 5.0),
        c("general_two_line", "general", 10.2 + 5.0),
        c("breaking", "breaking", 5.0),
        c("desk", "desk", 2.0),
        c("sports_second_speaker", "sports", 5.0),
        c("life_single", "life", 5.0),
        c("on_location", "on-location", 5.0),
        c("segment", "segment", 5.0),
        c("ad_break", "ad-break", 5.0),
        c("clean_feed", "clean-feed", 5.0),
        c("no_header", "no-header", 5.0),
        Case { name: "slide_in", config: "general", style: TransitionStyle::Slide, t: 0.35, tweak: none },
        Case { name: "fade_in", config: "general", style: TransitionStyle::Fade, t: 0.3, tweak: none },
        Case {
            name: "rounded_custom_colors",
            config: "general",
            style: TransitionStyle::Wipe,
            t: 5.0,
            tweak: |p| {
                p.theme.layout.radius = 12.0;
                p.theme.palette.primary = "#7A1022".parse().unwrap();
                p.theme.palette.secondary = "#F2B705".parse().unwrap();
                p.theme.crawl.separator = SeparatorShape::Diamond;
                p.theme.layout.uppercase = false;
            },
        },
        Case {
            name: "builtin_logo_edits",
            config: "general",
            style: TransitionStyle::Wipe,
            t: 5.0,
            tweak: |p| {
                if let LogoSource::Builtin(b) = &mut p.theme.logo.source {
                    b.season_text = "SEASON 26".into();
                    for (_, c) in b.gradient.iter_mut() {
                        *c = c.lerp("#C0392B".parse().unwrap(), 0.7);
                    }
                }
            },
        },
        Case { name: "switch_general_to_location", config: "", style: TransitionStyle::Wipe, t: 40.25, tweak: none },
        Case {
            name: "scaled_margins",
            config: "desk",
            style: TransitionStyle::Wipe,
            t: 2.0,
            tweak: |p| {
                p.theme.layout.scale = 0.75;
                p.theme.layout.margin_x = 200.0;
                p.theme.layout.margin_bottom = 120.0;
            },
        },
    ]
}

fn project_for(case: &Case) -> Project {
    let mut p = presets::ntv_project();
    p.theme.motion.apply_style(case.style);
    if !case.config.is_empty() {
        p.rundown = Rundown {
            segments: vec![Segment { config: case.config.into(), duration: 1000.0, note: String::new() }],
            intro: false,
            outro: false,
        };
    }
    (case.tweak)(&mut p);
    p
}

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests")
}

fn encode(path: &PathBuf, rgba: &[u8]) {
    let f = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), W, H);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgba).unwrap();
}

fn decode(path: &PathBuf) -> Option<Vec<u8>> {
    let dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).ok()?));
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    Some(buf)
}

#[test]
fn golden_frames() {
    let update = std::env::var("UPDATE_GOLDEN").is_ok();
    let golden_dir = dir().join("golden");
    let out_dir = dir().join("output");
    std::fs::create_dir_all(&golden_dir).unwrap();
    let mut r = Renderer::new(ntg_fonts::FontLibrary::bundled_only());
    let mut failures = Vec::new();
    for case in cases() {
        let p = project_for(&case);
        let pm = r.render(&p, case.t, &FrameOptions::export(W, H, None));
        let actual = to_straight_rgba(&pm);
        let path = golden_dir.join(format!("{}.png", case.name));
        if update || !path.exists() {
            encode(&path, &actual);
            continue;
        }
        let expected = decode(&path).expect("golden decodes");
        assert_eq!(expected.len(), actual.len(), "{}: size changed", case.name);
        let mut bad = 0usize;
        let mut diff = vec![0u8; actual.len()];
        for (i, (a, e)) in actual.chunks_exact(4).zip(expected.chunks_exact(4)).enumerate() {
            let d = a.iter().zip(e).map(|(x, y)| x.abs_diff(*y)).max().unwrap();
            if d > 24 {
                bad += 1;
                diff[i * 4..i * 4 + 4].copy_from_slice(&[255, 0, 0, 255]);
            }
        }
        let limit = (W * H) as usize / 500; // 0.2% of pixels
        if bad > limit {
            std::fs::create_dir_all(&out_dir).unwrap();
            encode(&out_dir.join(format!("{}.png", case.name)), &actual);
            encode(&out_dir.join(format!("{}_diff.png", case.name)), &diff);
            failures.push(format!("{}: {bad} pixels differ (limit {limit})", case.name));
        }
    }
    assert!(failures.is_empty(), "golden mismatches:\n{}", failures.join("\n"));
}

#[test]
fn alpha_is_transparent_outside_graphics() {
    let mut r = Renderer::new(ntg_fonts::FontLibrary::bundled_only());
    let p = presets::ntv_project();
    let pm = r.render(&p, 5.0, &FrameOptions::export(W, H, None));
    assert_eq!(pm.pixel(W / 2, 10).unwrap().alpha(), 0, "top of frame is empty");
    assert_eq!(pm.pixel(W / 2, H / 2).unwrap().alpha(), 0, "middle of frame is empty");
    // Crawl background is opaque
    let crawl_y = H - 35;
    assert_eq!(pm.pixel(W / 4, crawl_y).unwrap().alpha(), 255);
    // Non-alpha export fills the background
    let pm = r.render(&p, 5.0, &FrameOptions::export(W, H, Some(ntg_core::Rgba::rgb(0, 255, 0))));
    let px = pm.pixel(W / 2, 10).unwrap();
    assert_eq!((px.green(), px.alpha()), (255, 255));
}

#[test]
fn deterministic() {
    let mut r1 = Renderer::new(ntg_fonts::FontLibrary::bundled_only());
    let mut r2 = Renderer::new(ntg_fonts::FontLibrary::bundled_only());
    let p = presets::ntv_project();
    for t in [0.0, 0.33, 12.7, 41.0, 99.9] {
        let a = r1.render(&p, t, &FrameOptions::export(W, H, None));
        // Render something else in between to dirty caches.
        r1.render(&p, t + 3.0, &FrameOptions::export(320, 180, None));
        let b = r2.render(&p, t, &FrameOptions::export(W, H, None));
        assert!(a.data() == b.data(), "frame at {t} differs between renderers");
    }
}
