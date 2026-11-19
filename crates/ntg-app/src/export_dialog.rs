//! Export settings window, laid out like an NLE export dialog.

use crate::widgets::timecode_field;
use egui::{RichText, Ui};
use ntg_core::model::*;
use ntg_core::timecode::{self, FrameRate};
use ntg_export::{Job, Progress, Report};
use ntg_fonts::FontLibrary;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

enum Msg {
    Progress(Progress),
    Done(Result<Report, String>),
}

struct Running {
    rx: mpsc::Receiver<Msg>,
    cancel: Arc<AtomicBool>,
    progress: Progress,
}

#[derive(Default)]
pub struct ExportDialog {
    pub open: bool,
    running: Option<Running>,
    result: Option<Result<Report, String>>,
    custom_rate: String,
    use_in_out: bool,
}

impl ExportDialog {
    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    pub fn poll(&mut self) -> bool {
        let Some(r) = &mut self.running else { return false };
        let mut done = None;
        while let Ok(m) = r.rx.try_recv() {
            match m {
                Msg::Progress(p) => r.progress = p,
                Msg::Done(res) => done = Some(res),
            }
        }
        if let Some(res) = done {
            self.result = Some(res);
            self.running = None;
        }
        true
    }

    fn start(
        &mut self,
        p: &Project,
        fonts: &FontLibrary,
        ffmpeg: Option<PathBuf>,
        ctx: egui::Context,
        in_out: Option<(f64, f64)>,
    ) {
        let mut project = p.clone();
        if self.use_in_out {
            project.export.range = in_out;
        } else {
            project.export.range = None;
        }
        let output = PathBuf::from(&project.export.output);
        let fonts = fonts.fork();
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let c2 = cancel.clone();
        std::thread::Builder::new()
            .name("export".into())
            .spawn(move || {
                let job = Job { project, output, ffmpeg, threads: 0 };
                let mut last = std::time::Instant::now();
                let tx2 = tx.clone();
                let ctx2 = ctx.clone();
                let res = ntg_export::run(
                    &job,
                    &fonts,
                    &mut |pr| {
                        if last.elapsed().as_millis() > 100 || pr.done == pr.total {
                            last = std::time::Instant::now();
                            let _ = tx2.send(Msg::Progress(pr.clone()));
                            ctx2.request_repaint();
                        }
                    },
                    &c2,
                );
                let _ = tx.send(Msg::Done(res.map_err(|e| e.to_string())));
                ctx.request_repaint();
            })
            .expect("spawn export thread");
        self.result = None;
        self.running = Some(Running { rx, cancel, progress: Progress::default() });
    }

    pub fn cancel(&mut self) {
        if let Some(r) = &self.running {
            r.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        p: &mut Project,
        fonts: &FontLibrary,
        ffmpeg: Option<PathBuf>,
        in_out: Option<(f64, f64)>,
    ) -> bool {
        if !self.open {
            return false;
        }
        let mut changed = false;
        let mut open = self.open;
        egui::Window::new("Export").open(&mut open).default_width(460.0).collapsible(false).resizable(true).show(
            ctx,
            |ui| {
                let busy = self.running.is_some();
                ui.add_enabled_ui(!busy, |ui| {
                    changed |= self.settings(ui, p, ffmpeg.is_some(), in_out);
                });
                ui.separator();
                self.footer(ui, p, fonts, ffmpeg.clone(), in_out);
            },
        );
        if !open && self.running.is_none() {
            self.open = false;
        }
        changed
    }

    fn settings(&mut self, ui: &mut Ui, p: &mut Project, have_ffmpeg: bool, in_out: Option<(f64, f64)>) -> bool {
        let before = p.export.clone();
        let total_rundown = p.rundown.total_seconds();
        let e = &mut p.export;
        egui::Grid::new("export_grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            let lbl0 = ui.label("Format").id;
            egui::ComboBox::from_id_salt("fmt").selected_text(e.format.label()).width(260.0).show_ui(ui, |ui| {
                for f in ExportFormat::ALL {
                    ui.selectable_value(&mut e.format, f, f.label());
                }
            }).response.labelled_by(lbl0);
            ui.end_row();

            ui.label("Resolution");
            ui.horizontal(|ui| {
                let current = RESOLUTION_PRESETS.iter().find(|r| r.1 == e.width && r.2 == e.height).map(|r| r.0).unwrap_or("Custom");
                egui::ComboBox::from_id_salt("res").selected_text(current).width(150.0).show_ui(ui, |ui| {
                    for (name, w, h) in RESOLUTION_PRESETS {
                        if ui.selectable_label(e.width == w && e.height == h, name).clicked() {
                            e.width = w;
                            e.height = h;
                        }
                    }
                });
                ui.add(egui::DragValue::new(&mut e.width).range(16..=MAX_DIMENSION));
                let lbl2 = ui.label("×").id;
                ui.add(egui::DragValue::new(&mut e.height).range(16..=MAX_DIMENSION)).labelled_by(lbl2);
            });
            ui.end_row();

            ui.label("Frame rate");
            ui.horizontal(|ui| {
                let label = e.rate.label();
                egui::ComboBox::from_id_salt("fps").selected_text(&label).width(110.0).show_ui(ui, |ui| {
                    for (name, r) in FrameRate::PRESETS {
                        ui.selectable_value(&mut e.rate, r, name);
                    }
                });
                if self.custom_rate.is_empty() {
                    self.custom_rate = format!("{}/{}", e.rate.num, e.rate.den);
                }
                let r = ui.add(egui::TextEdit::singleline(&mut self.custom_rate).desired_width(90.0).hint_text("e.g. 120"));
                if r.lost_focus() {
                    if let Ok(rate) = FrameRate::parse(&self.custom_rate) {
                        e.rate = rate;
                    }
                    self.custom_rate.clear();
                }
                let mut df = e.rate.drop_frame;
                if ui.add_enabled(e.rate.supports_drop_frame(), egui::Checkbox::new(&mut df, "Drop frame")).changed() {
                    e.rate.drop_frame = df;
                }
            });
            ui.end_row();

            ui.label("Duration");
            ui.horizontal(|ui| {
                let rate = e.rate;
                timecode_field(ui, "dur", &mut e.duration, rate, 110.0).on_hover_text("hh:mm:ss:ff, hh:mm:ss, hh:mm, or e.g. 90s");
                let frames = e.frame_count();
                ui.label(RichText::new(format!("{frames} frames · {:.3} s", rate.frames_to_seconds(frames))).weak());
                if ui.small_button("Match rundown").clicked() && total_rundown > 0.0 {
                    e.duration = total_rundown + if p.rundown.outro { 1.5 } else { 0.0 };
                }
            });
            ui.end_row();

            ui.label("Start timecode");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut e.start_timecode).desired_width(110.0).font(egui::TextStyle::Monospace));
                if let Err(err) = timecode::parse_duration(&e.start_timecode, e.rate) {
                    ui.label(RichText::new(err.to_string()).small().color(ui.visuals().warn_fg_color));
                }
            });
            ui.end_row();

            if e.format.uses_bitrate() {
                ui.label("Bitrate");
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("rc").selected_text(e.rate_control.label()).show_ui(ui, |ui| {
                            for rc in RateControl::ALL {
                                ui.selectable_value(&mut e.rate_control, rc, rc.label());
                            }
                        });
                        ui.checkbox(&mut e.two_pass, "Two-pass");
                    });
                    if e.rate_control == RateControl::Quality {
                        let max = if e.format == ExportFormat::Vp9Webm { 63 } else { 51 };
                        ui.add(egui::Slider::new(&mut e.quality, 0..=max).text("quality (lower is better)"));
                    } else {
                        let mut target = e.bitrate_kbps as f32 / 1000.0;
                        let mut maxb = e.max_bitrate_kbps as f32 / 1000.0;
                        ui.horizontal(|ui| {
                            ui.label("Target");
                            if ui.add(egui::DragValue::new(&mut target).range(0.1..=800.0).speed(0.1).suffix(" Mb/s")).changed() {
                                e.bitrate_kbps = (target * 1000.0).round() as u32;
                            }
                            if e.rate_control == RateControl::Vbr {
                                ui.label("Max");
                                if ui.add(egui::DragValue::new(&mut maxb).range(0.1..=1000.0).speed(0.1).suffix(" Mb/s")).changed() {
                                    e.max_bitrate_kbps = (maxb * 1000.0).round() as u32;
                                }
                            }
                        });
                        let mb = e.bitrate_kbps as f64 / 8000.0 * e.duration;
                        ui.label(RichText::new(format!("About {:.0} MB", mb)).weak().small());
                    }
                });
                ui.end_row();
            }

            ui.label("Transparency");
            ui.vertical(|ui| {
                ui.add_enabled(e.format.supports_alpha(), egui::Checkbox::new(&mut e.alpha, "Export with alpha"));
                if !e.format.supports_alpha() {
                    ui.label(RichText::new("This format has no alpha channel; the background color is used.").weak().small());
                }
                if !e.effective_alpha() {
                    ui.horizontal(|ui| {
                        ui.label("Background");
                        crate::widgets::color_field_named(ui, "Background", &mut e.background);
                    });
                }
            });
            ui.end_row();

            ui.label("Range");
            ui.vertical(|ui| {
                ui.radio_value(&mut self.use_in_out, false, "Whole duration");
                ui.add_enabled(in_out.is_some(), egui::RadioButton::new(self.use_in_out, "In to out")).clicked().then(|| self.use_in_out = true);
                if let Some((a, b)) = in_out {
                    ui.label(RichText::new(format!("{} – {}", timecode::format_timecode(e.rate.seconds_to_frames(a), e.rate), timecode::format_timecode(e.rate.seconds_to_frames(b), e.rate))).weak().small());
                }
            });
            ui.end_row();

            ui.label("Files");
            ui.vertical(|ui| {
                ui.radio_value(&mut e.clip_mode, ClipMode::Full, "One file for the whole timeline");
                ui.radio_value(&mut e.clip_mode, ClipMode::SegmentClips, "In, loop and out clips for each segment");
                if e.clip_mode == ClipMode::SegmentClips {
                    ui.label(
                        RichText::new("For when switch times aren't known yet: cut the in clip where a segment starts, stretch the loop as long as needed, and end with the out clip.")
                            .weak()
                            .small(),
                    );
                }
            });
            ui.end_row();

            ui.label("Save to");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut e.output).desired_width(260.0).hint_text("Choose a location"));
                if ui.button("Browse…").clicked() {
                    let picked = if e.format == ExportFormat::PngSequence || e.clip_mode == ClipMode::SegmentClips && e.format == ExportFormat::PngSequence {
                        rfd::FileDialog::new().set_title("Folder for the PNG sequence").pick_folder().map(|d| d.join("ticker"))
                    } else {
                        rfd::FileDialog::new().set_file_name(format!("ticker.{}", e.format.extension())).save_file()
                    };
                    if let Some(path) = picked {
                        e.output = path.to_string_lossy().into_owned();
                    }
                }
            });
            ui.end_row();
        });
        if e.format.needs_ffmpeg() && !have_ffmpeg {
            ui.label(
                RichText::new(
                    "ffmpeg wasn't found. PNG sequences work without it; set its location in Settings for video.",
                )
                .color(ui.visuals().warn_fg_color),
            );
        }
        for problem in e.validate() {
            ui.label(RichText::new(problem).color(ui.visuals().warn_fg_color));
        }
        before != p.export
    }

    fn footer(
        &mut self,
        ui: &mut Ui,
        p: &Project,
        fonts: &FontLibrary,
        ffmpeg: Option<PathBuf>,
        in_out: Option<(f64, f64)>,
    ) {
        if let Some(r) = &self.running {
            let pr = &r.progress;
            ui.add(egui::ProgressBar::new(pr.fraction()).show_percentage());
            let eta = pr.eta().map(|d| format!(" · about {} left", fmt_dur(d.as_secs()))).unwrap_or_default();
            ui.label(format!("{} — frame {} of {}{eta}", pr.file, pr.done, pr.total));
            if ui.button("Cancel").clicked() {
                self.cancel();
            }
            return;
        }
        match &self.result {
            Some(Ok(rep)) => {
                ui.label(
                    RichText::new(format!(
                        "Done: {} frames in {:.1} s{}",
                        rep.frames,
                        rep.elapsed.as_secs_f64(),
                        rep.encoder.as_ref().map(|e| format!(" with {e}")).unwrap_or_default()
                    ))
                    .strong(),
                );
                for n in &rep.notes {
                    ui.label(RichText::new(n).small().weak());
                }
                for f in rep.files.iter().take(12) {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(f.display().to_string()).small().monospace());
                        if ui.small_button("Show").clicked() {
                            reveal(f);
                        }
                    });
                }
            }
            Some(Err(e)) => {
                ui.label(RichText::new(e).color(ui.visuals().error_fg_color));
            }
            None => {}
        }
        let ok = p.export.validate().is_empty()
            && !p.export.output.trim().is_empty()
            && (!p.export.format.needs_ffmpeg() || ffmpeg.is_some());
        ui.horizontal(|ui| {
            if ui.add_enabled(ok, egui::Button::new(RichText::new("Export").strong())).clicked() {
                self.start(p, fonts, ffmpeg, ui.ctx().clone(), in_out);
            }
            if p.export.output.trim().is_empty() {
                ui.label(RichText::new("Choose where to save first.").weak());
            }
        });
    }
}

fn fmt_dur(s: u64) -> String {
    if s >= 3600 {
        format!("{}h {:02}m", s / 3600, (s % 3600) / 60)
    } else if s >= 60 {
        format!("{}m {:02}s", s / 60, s % 60)
    } else {
        format!("{s}s")
    }
}

/// Opens the file manager at a file.
pub fn reveal(path: &std::path::Path) {
    let target =
        if path.is_dir() { path.to_path_buf() } else { path.parent().map(|p| p.to_path_buf()).unwrap_or_default() };
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg("-R").arg(path).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(&target).spawn();
    let _ = target;
}
