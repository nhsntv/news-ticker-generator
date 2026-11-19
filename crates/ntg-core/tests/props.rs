//! Property tests: random inputs must never panic and round trips must be exact.

use ntg_core::easing::Easing;
use ntg_core::model::*;
use ntg_core::timecode::{self, FrameRate};
use ntg_core::{parse, presets, timing};
use proptest::prelude::*;

fn rates() -> impl Strategy<Value = FrameRate> {
    prop::sample::select(FrameRate::PRESETS.iter().map(|p| p.1).collect::<Vec<_>>())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

    #[test]
    fn timecode_round_trip(frames in 0u64..20_000_000, rate in rates()) {
        let tc = timecode::frames_to_timecode(frames, rate);
        prop_assert_eq!(timecode::timecode_to_frames(tc, rate, "").unwrap(), frames);
        // And through text.
        let text = tc.to_string();
        prop_assert_eq!(timecode::parse_duration(&text, rate).unwrap(), frames);
    }

    #[test]
    fn duration_parser_never_panics(s in ".{0,40}", rate in rates()) {
        let _ = timecode::parse_duration(&s, rate);
        let _ = FrameRate::parse(&s);
    }

    #[test]
    fn duration_parser_handles_numbers(a in 0u64..200, b in 0u64..200, c in 0u64..200, d in 0u64..200, rate in rates()) {
        let _ = timecode::parse_duration(&format!("{a}:{b}:{c}:{d}"), rate);
        let _ = timecode::parse_duration(&format!("{a}:{b};{c}"), rate);
    }

    #[test]
    fn easing_is_finite(x1 in -10f32..10.0, y1 in -10f32..10.0, x2 in -10f32..10.0, y2 in -10f32..10.0, t in -1f32..2.0,
                        k in -100f32..5000.0, c in -10f32..500.0, m in -1f32..50.0) {
        for e in [Easing::bezier(x1, y1, x2, y2), Easing::Spring { stiffness: k, damping: c, mass: m }] {
            let v = e.sanitized().eval(t);
            prop_assert!(v.is_finite());
            prop_assert_eq!(e.eval(0.0), 0.0);
            prop_assert_eq!(e.eval(1.0), 1.0);
        }
    }

    #[test]
    fn text_parsers_never_panic(s in "\\PC{0,200}") {
        for l in parse::lines(&s) {
            let _ = parse::headline(&l, "News", parse::SubStyle::Auto);
            let _ = parse::headline(&l, "", parse::SubStyle::Byline);
        }
        let _ = parse::speakers(&s, 4);
    }

    #[test]
    fn project_loader_never_panics(s in "\\PC{0,300}") {
        let _ = Project::from_json(&s);
    }

    #[test]
    fn mutated_projects_evaluate(
        scale in -5f32..50.0, hold in -10f32..1e6, gap in -1f32..100.0, speed in -100f32..1e6,
        info in -1f32..100.0, dur in -100f64..1e6, t in -10f64..1e7, fps in 1u32..500,
    ) {
        let mut p = presets::ntv_project();
        p.theme.layout.scale = scale;
        p.theme.motion.hold_seconds = hold;
        p.theme.motion.gap_seconds = gap;
        p.theme.crawl.speed = speed;
        p.theme.bug.info_seconds = info;
        p.rundown.segments[0].duration = dur;
        p.export.rate = FrameRate::ndf(fps, 1);
        // Through JSON so the loader's sanitizer runs.
        let p = Project::from_json(&p.to_json()).unwrap();
        let s = timing::evaluate(&p, t);
        for h in &s.headers {
            prop_assert!(h.pose.text_opacity.is_finite());
        }
        for b in &s.bugs {
            prop_assert!(b.info_pos.is_finite() && b.opacity.is_finite());
        }
    }
}

#[test]
fn json_round_trip_is_lossless() {
    let p = presets::ntv_project();
    let q = Project::from_json(&p.to_json()).unwrap();
    assert_eq!(p, q);
}

#[test]
fn older_files_with_missing_fields_load() {
    let p = Project::from_json(r#"{"name":"old","configs":[{"id":"a","queue":"Hi"}]}"#).unwrap();
    assert_eq!(p.configs[0].id, "a");
    assert_eq!(p.rundown.segments[0].config, "a");
    assert!(Project::from_json(r#"{"format_version": 999}"#).is_err());
}

#[test]
#[ignore]
fn stress_huge_rundown_evaluates() {
    let mut p = presets::ntv_project();
    let ids: Vec<String> = p.configs.iter().map(|c| c.id.clone()).collect();
    p.rundown.segments = (0..10_000)
        .map(|i| Segment { config: ids[i % ids.len()].clone(), duration: 8.64, note: String::new() })
        .collect();
    let pl = timing::placement(&p);
    for i in 0..5000 {
        let _ = timing::evaluate_with(&p, &pl, i as f64 * 17.28);
    }
    // 24 hours in, still sane.
    let s = timing::evaluate_with(&p, &pl, 86_399.0);
    assert!(s.on_air.is_some());
}
