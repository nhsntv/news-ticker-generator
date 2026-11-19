//! News Ticker Generator desktop editor.

pub mod app;
pub mod export_dialog;
pub mod fonts_ui;
pub mod inspector;
pub mod timeline;
pub mod updater;
pub mod widgets;

pub use app::TickerApp;

pub const APP_NAME: &str = "News Ticker Generator";

/// Adds installed fonts with wide Unicode coverage as fallbacks for the UI,
/// so text typed in any script shows up in the editor's text boxes.
pub fn install_ui_fallback_fonts(ctx: &egui::Context, fonts: &ntg_fonts::FontLibrary) {
    const CANDIDATES: &[&str] = &[
        "Segoe UI",
        "Arial Unicode MS",
        "Noto Sans",
        "DejaVu Sans",
        "Arial",
        "Noto Sans Hebrew",
        "Noto Sans Arabic",
        "Noto Sans Devanagari",
        "Noto Sans Thai",
        "Noto Sans CJK SC",
        "Microsoft YaHei",
        "PingFang SC",
        "Hiragino Sans",
        "Apple SD Gothic Neo",
        "Malgun Gothic",
        "Segoe UI Symbol",
        "Segoe UI Emoji",
    ];
    const BUDGET: usize = 80 * 1024 * 1024;
    let mut defs = egui::FontDefinitions::default();
    let mut used = 0usize;
    let db = fonts.db();
    for name in CANDIDATES {
        let Some(face) = db
            .faces()
            .find(|f| f.families.iter().any(|(n, _)| n == name) && f.style == ntg_fonts::fontdb::Style::Normal)
        else {
            continue;
        };
        let Some(data) = db.with_face_data(face.id, |d, index| (d.to_vec(), index)) else { continue };
        if used + data.0.len() > BUDGET {
            continue;
        }
        used += data.0.len();
        let key = format!("fallback-{name}");
        let mut fd = egui::FontData::from_owned(data.0);
        fd.index = data.1;
        defs.font_data.insert(key.clone(), std::sync::Arc::new(fd));
        for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            defs.families.entry(fam).or_default().push(key.clone());
        }
    }
    ctx.set_fonts(defs);
}

/// Starts the editor window.
pub fn run(open: Option<std::path::PathBuf>) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_inner_size([1600.0, 960.0])
            .with_min_inner_size([1100.0, 700.0])
            .with_app_id("news-ticker-generator")
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../icons/icon-256.png")).unwrap_or_default()),
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| {
            let mut app = TickerApp::from_creation_context(cc);
            if let Some(p) = open {
                let _ = app.open_path(&p);
            }
            Ok(Box::new(app))
        }),
    )
}
