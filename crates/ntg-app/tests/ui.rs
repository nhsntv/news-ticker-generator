//! UI tests: drive the real editor headlessly through its accessibility tree.
//! Includes spam tests that hammer controls to catch panics and state drift.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ntg_app::TickerApp;
use ntg_fonts::FontLibrary;

fn harness() -> Harness<'static, TickerApp> {
    let app = TickerApp::headless(FontLibrary::bundled_only());
    let h = Harness::builder()
        .with_size(egui::Vec2::new(1600.0, 960.0))
        .build_ui_state(|ui, app: &mut TickerApp| app.frame(ui), app);
    // Same as the app: draw a box for characters no UI font covers.
    h.ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
    h
}

#[test]
fn tabs_and_dialogs_open() {
    let mut h = harness();
    h.run_steps(2);
    h.get_by_label("Look").click();
    h.run_steps(2);
    h.get_by_label("Primary hex");
    h.get_by_label("Motion").click();
    h.run_steps(2);
    h.get_by_label("Hold time");
    h.get_by_label("Content").click();
    h.run_steps(2);
    h.get_by_label("Export…").click();
    h.run_steps(2);
    h.get_by_label("Frame rate");
    h.get_by_label("Drop frame");
    assert!(h.state().export.open);
}

#[test]
fn selecting_configurations_and_switching_tabs_spam() {
    let mut h = harness();
    h.run_steps(2);
    let names = ["Breaking", "Desk", "Sports", "Ad break", "Clean feed", "General", "Correspondent on location"];
    for round in 0..15 {
        for n in names {
            if let Some(node) = h.query_by_label(n) {
                node.click();
            }
            h.step();
        }
        for tab in ["Look", "Motion", "Content"] {
            h.get_by_label(tab).click();
            h.step();
        }
        // Scrub the playhead to a new time every round.
        h.state_mut().playhead = round as f64 * 3.7;
        h.step();
    }
}

#[test]
fn undo_redo_spam_returns_to_start() {
    let mut h = harness();
    h.run_steps(2);
    let original = h.state().project.clone();
    // Make 30 distinct edits, letting history record each.
    for i in 0..30 {
        h.state_mut().project.theme.layout.margin_x = 100.0 + i as f32;
        h.run_steps(2);
    }
    assert_eq!(h.state().project.theme.layout.margin_x, 129.0);
    for _ in 0..100 {
        h.state_mut().undo();
    }
    assert_eq!(h.state().project, original);
    for _ in 0..100 {
        h.state_mut().redo();
    }
    assert_eq!(h.state().project.theme.layout.margin_x, 129.0);
    // Interleaved spam must never panic.
    for i in 0..200 {
        if i % 3 == 0 {
            h.state_mut().redo()
        } else {
            h.state_mut().undo()
        }
        h.step();
    }
}

#[test]
fn playback_runs_and_loops() {
    let mut h = harness();
    h.run_steps(2);
    h.state_mut().tl.playing = true;
    h.state_mut().playhead = h.state().total_seconds() - 0.01;
    h.run_steps(10);
    assert!(h.state().playhead < 1.0, "looped back to start: {}", h.state().playhead);
}

#[test]
fn hostile_project_content_renders() {
    let mut h = harness();
    {
        let p = &mut h.state_mut().project;
        let c = &mut p.configs[0];
        c.queue = format!(
            "{}\n|||\n\u{202e}RTL override | שלום עולם | مرحبا\n🎉🎉🎉 | emoji headline 🎉 | 😀 / 🙃\n",
            "W".repeat(5000)
        );
        c.crawl.items = "x\n".repeat(3000);
        c.speakers = "\n\n\n".into();
        c.bug.info = "a".repeat(10_000);
        p.theme.layout.scale = 7.5;
        p.theme.header.headline.size = 400.0;
        p.theme.layout.radius = 80.0;
        p.rundown.segments[0].duration = 0.0;
    }
    for t in [0.0, 0.4, 5.0, 33.3] {
        h.state_mut().playhead = t;
        h.run_steps(2);
    }
}

#[test]
fn keyboard_transport() {
    let mut h = harness();
    h.run_steps(2);
    h.state_mut().playhead = 10.0;
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(1);
    let fd = h.state().project.export.rate.frames_to_seconds(1);
    assert!((h.state().playhead - (10.0 + fd)).abs() < 1e-9);
    h.key_press(egui::Key::Home);
    h.run_steps(1);
    assert_eq!(h.state().playhead, 0.0);
    h.key_press(egui::Key::Space);
    h.run_steps(1);
    assert!(h.state().tl.playing);
    h.key_press(egui::Key::K);
    h.run_steps(1);
    assert!(!h.state().tl.playing);
}

#[test]
fn save_and_reopen_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("show.ntproj");
    let mut h = harness();
    h.state_mut().project.configs[0].tab = "Weather".into();
    h.state_mut().project.theme.palette.primary = "#123456".parse().unwrap();
    h.state_mut().save_to(&path).unwrap();
    assert!(!h.state().is_dirty());
    let mut other = TickerApp::headless(FontLibrary::bundled_only());
    other.open_path(&path).unwrap();
    assert_eq!(other.project, h.state().project);
    // Corrupt files give an error instead of a crash.
    std::fs::write(&path, "{ not json").unwrap();
    assert!(other.open_path(&path).is_err());
    std::fs::write(&path, "").unwrap();
    assert!(other.open_path(&path).is_err());
}
