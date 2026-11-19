//! Font picker: installed fonts (built-in, system, downloaded) and the
//! Google Fonts catalog in one searchable list.

use egui::{RichText, Ui};
use ntg_core::model::{FontSpec, TextStyle, Theme};
use ntg_fonts::{FontLibrary, Source, google};
use std::path::PathBuf;
use std::sync::mpsc;

/// Every text role in the theme, with a label for the UI.
pub fn text_roles(t: &mut Theme) -> Vec<(&'static str, &mut TextStyle)> {
    let h = &mut t.header;
    vec![
        ("Headline", &mut h.headline),
        ("Tab", &mut h.tab),
        ("Subline", &mut h.sub),
        ("Byline name", &mut h.byline_name),
        ("Byline role", &mut h.byline_role),
        ("Byline chip", &mut h.chip),
        ("Speaker name", &mut h.speaker_name),
        ("Speaker role", &mut h.speaker_role),
        ("Location label", &mut h.location_label),
        ("Location", &mut h.location),
        ("Bug tag", &mut t.bug.tag),
        ("Bug logo text", &mut t.bug.logo_text),
        ("Bug info", &mut t.bug.info),
        ("Crawl", &mut t.crawl.text),
        ("Crawl tag", &mut t.crawl.tag),
    ]
}

pub struct Download {
    pub family: String,
    rx: mpsc::Receiver<Result<Vec<PathBuf>, String>>,
}

#[derive(Default)]
pub struct FontPicker {
    pub open: bool,
    /// Text role being edited (label from `text_roles`), or "Season text".
    pub target: String,
    pub search: String,
    pub pending: Option<Download>,
    pub message: Option<String>,
}

pub enum Choice {
    None,
    Pick(String, FontSpec),
}

impl FontPicker {
    pub fn open_for(&mut self, target: &str) {
        self.open = true;
        self.target = target.to_string();
        self.search.clear();
        self.message = None;
    }

    /// Finishes downloads (loading files into `fonts`). Returns true when fonts changed.
    pub fn poll(&mut self, fonts: &mut FontLibrary) -> bool {
        let Some(d) = &self.pending else { return false };
        match d.rx.try_recv() {
            Ok(Ok(files)) => {
                for f in &files {
                    let _ = fonts.add_font_file(f);
                }
                self.message = Some(format!("Downloaded {} ({} styles).", d.family, files.len()));
                self.pending = None;
                true
            }
            Ok(Err(e)) => {
                self.message = Some(e);
                self.pending = None;
                false
            }
            Err(mpsc::TryRecvError::Empty) => false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.pending = None;
                false
            }
        }
    }

    fn start_download(&mut self, family: &str, cache: Option<PathBuf>, ctx: egui::Context) {
        let Some(dir) = cache else {
            self.message = Some("No font cache folder is available on this system.".into());
            return;
        };
        let (tx, rx) = mpsc::channel();
        let fam = family.to_string();
        std::thread::spawn(move || {
            let r = google::download(&fam, &[], &dir.join("google")).map_err(|e| e.to_string());
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        self.pending = Some(Download { family: family.to_string(), rx });
        self.message = None;
    }

    pub fn show(&mut self, ctx: &egui::Context, fonts: &FontLibrary, current: &FontSpec) -> Choice {
        let mut choice = Choice::None;
        if !self.open {
            return choice;
        }
        let mut open = self.open;
        egui::Window::new(format!("Font: {}", self.target))
            .open(&mut open)
            .default_size([420.0, 520.0])
            .collapsible(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Search");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text("Family name")
                            .desired_width(f32::INFINITY),
                    );
                });
                if let Some(m) = &self.message {
                    ui.label(RichText::new(m).weak());
                }
                if let Some(d) = &self.pending {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(format!("Downloading {}…", d.family));
                    });
                }
                ui.separator();
                let q = self.search.trim().to_lowercase();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.label(RichText::new("Installed").strong());
                    let mut shown = 0;
                    for f in fonts.families() {
                        if !q.is_empty() && !f.name.to_lowercase().contains(&q) {
                            continue;
                        }
                        shown += 1;
                        if shown > 300 {
                            ui.label(RichText::new("Keep typing to narrow the list.").weak());
                            break;
                        }
                        ui.horizontal(|ui| {
                            let selected = f.name.eq_ignore_ascii_case(&current.family);
                            if ui.selectable_label(selected, &f.name).clicked() {
                                let weight = f
                                    .styles
                                    .iter()
                                    .map(|s| s.0)
                                    .min_by_key(|w| w.abs_diff(current.weight))
                                    .unwrap_or(400);
                                choice = Choice::Pick(
                                    self.target.clone(),
                                    FontSpec { family: f.name.clone(), weight, italic: false },
                                );
                            }
                            ui.label(RichText::new(f.source.label()).weak().small());
                        });
                    }
                    ui.add_space(8.0);
                    ui.label(RichText::new("Google Fonts").strong());
                    for e in google::catalog().search(&q, 80) {
                        if fonts.has_family(&e.family) {
                            continue;
                        }
                        ui.horizontal(|ui| {
                            ui.label(&e.family);
                            ui.label(RichText::new(&e.category).weak().small());
                            let busy = self.pending.is_some();
                            if ui.add_enabled(!busy, egui::Button::new("Download")).clicked() {
                                self.start_download(
                                    &e.family,
                                    fonts.cache_dir().map(|p| p.to_path_buf()),
                                    ui.ctx().clone(),
                                );
                            }
                        });
                    }
                });
            });
        self.open = open;
        if matches!(choice, Choice::Pick(..)) {
            self.open = false;
        }
        choice
    }
}

/// Weight dropdown limited to what's installed (plus the current value).
pub fn weight_combo(ui: &mut Ui, fonts: &FontLibrary, spec: &mut FontSpec, id: &str) -> bool {
    let mut weights: Vec<u16> = fonts
        .families()
        .iter()
        .find(|f| f.name.eq_ignore_ascii_case(&spec.family))
        .map(|f| f.styles.iter().map(|s| s.0).collect())
        .unwrap_or_default();
    if !weights.contains(&spec.weight) {
        weights.push(spec.weight);
    }
    weights.sort();
    weights.dedup();
    let mut changed = false;
    egui::ComboBox::from_id_salt(id).selected_text(weight_name(spec.weight)).width(110.0).show_ui(ui, |ui| {
        for w in weights {
            changed |= ui.selectable_value(&mut spec.weight, w, weight_name(w)).changed();
        }
    });
    changed
}

pub fn weight_name(w: u16) -> String {
    let n = match w {
        100 => "Thin",
        200 => "Extra light",
        300 => "Light",
        400 => "Regular",
        500 => "Medium",
        600 => "Semibold",
        700 => "Bold",
        800 => "Extra bold",
        900 => "Black",
        _ => "",
    };
    if n.is_empty() { w.to_string() } else { format!("{w} {n}") }
}

/// Short warning when a family isn't installed (rendering falls back).
pub fn missing_note(fonts: &FontLibrary, spec: &FontSpec) -> Option<String> {
    if !fonts.has_family(&spec.family) {
        return Some(if google::catalog().get(&spec.family).is_some() {
            format!("{} isn't installed; download it from the font list.", spec.family)
        } else {
            format!("{} isn't installed; a fallback font is used.", spec.family)
        });
    }
    if !fonts.has_style(&spec.family, spec.weight, spec.italic) {
        return Some(format!("{} has no {} weight; the nearest one is used.", spec.family, spec.weight));
    }
    let _ = Source::Bundled;
    None
}
