//! The editor window.

use crate::export_dialog::ExportDialog;
use crate::fonts_ui::{self, Choice, FontPicker};
use crate::inspector::{self, Tab};
use crate::timeline::{self, TimelineState};
use crate::updater::{self, Status, Updater};
use crate::widgets::timecode_field;
use egui::{
    Color32, Key, KeyboardShortcut, Modifiers, Pos2, Rect, RichText, Stroke, TextureHandle, TextureOptions, Ui, Vec2,
};
use ntg_core::model::*;
use ntg_fonts::FontLibrary;
use ntg_render::{FrameOptions, Renderer};
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const SETTINGS_KEY: &str = "ntg-settings";
const MAX_HISTORY: usize = 200;
const MAX_RECENT: usize = 8;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub ffmpeg_path: String,
    pub check_updates: bool,
    pub skipped_version: String,
    pub recent: Vec<String>,
    pub autosave_seconds: u64,
    pub show_safe_areas: bool,
    pub transparency_grid: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ffmpeg_path: String::new(),
            check_updates: true,
            skipped_version: String::new(),
            recent: Vec::new(),
            autosave_seconds: 60,
            show_safe_areas: false,
            transparency_grid: false,
        }
    }
}

/// Undo history of serialized project states.
pub struct History {
    states: Vec<String>,
    idx: usize,
}

impl History {
    fn new(initial: String) -> Self {
        Self { states: vec![initial], idx: 0 }
    }
    fn current(&self) -> &str {
        &self.states[self.idx]
    }
    fn push(&mut self, s: String) {
        self.states.truncate(self.idx + 1);
        self.states.push(s);
        if self.states.len() > MAX_HISTORY {
            self.states.remove(0);
        }
        self.idx = self.states.len() - 1;
    }
    fn undo(&mut self) -> Option<&str> {
        if self.idx == 0 {
            return None;
        }
        self.idx -= 1;
        Some(&self.states[self.idx])
    }
    fn redo(&mut self) -> Option<&str> {
        if self.idx + 1 >= self.states.len() {
            return None;
        }
        self.idx += 1;
        Some(&self.states[self.idx])
    }
    pub fn len(&self) -> usize {
        self.states.len()
    }
    pub fn is_empty(&self) -> bool {
        self.states.is_empty()
    }
}

pub struct TickerApp {
    pub project: Project,
    pub path: Option<PathBuf>,
    saved_json: String,
    pub history: History,
    last_edit: Instant,
    renderer: Renderer,
    preview: Option<TextureHandle>,
    preview_key: u64,
    pub playhead: f64,
    pub tl: TimelineState,
    pub selected_config: usize,
    tab: Tab,
    transition_key: Option<(bool, usize, usize)>,
    picker: FontPicker,
    pub export: ExportDialog,
    pub settings: Settings,
    settings_open: bool,
    about_open: bool,
    updater: Updater,
    update_prompt: bool,
    status: Option<(String, Instant)>,
    restore_prompt: Option<PathBuf>,
    confirm_close: bool,
    confirm_discard: Option<PendingAction>,
    allowed_close: bool,
    last_autosave: Instant,
    ffmpeg: Option<PathBuf>,
}

#[derive(Clone)]
enum PendingAction {
    New,
    Open(Option<PathBuf>),
}

pub fn autosave_path() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("news-ticker-generator").join("autosave.ntproj"))
}

fn hash_str(s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

impl TickerApp {
    /// Creates the app. `fonts` is injected so tests can use bundled fonts only.
    pub fn new(fonts: FontLibrary, settings: Settings) -> Self {
        let project = ntg_core::presets::ntv_project();
        let json = serde_json::to_string(&project).expect("serializes");
        let ffmpeg =
            ntg_export::ffmpeg::locate((!settings.ffmpeg_path.is_empty()).then(|| Path::new(&settings.ffmpeg_path)));
        let restore_prompt = autosave_path().filter(|p| p.is_file());
        Self {
            project,
            path: None,
            saved_json: json.clone(),
            history: History::new(json),
            last_edit: Instant::now(),
            renderer: Renderer::new(fonts),
            preview: None,
            preview_key: 0,
            playhead: 5.0,
            tl: TimelineState::default(),
            selected_config: 0,
            tab: Tab::Content,
            transition_key: None,
            picker: FontPicker::default(),
            export: ExportDialog::default(),
            settings,
            settings_open: false,
            about_open: false,
            updater: Updater::default(),
            update_prompt: false,
            status: None,
            restore_prompt,
            confirm_close: false,
            confirm_discard: None,
            allowed_close: false,
            last_autosave: Instant::now(),
            ffmpeg,
        }
    }

    /// No autosave, no restore prompt, no update checks: for tests and tools.
    pub fn headless(fonts: FontLibrary) -> Self {
        let settings = Settings { autosave_seconds: 0, check_updates: false, ..Settings::default() };
        let mut app = Self::new(fonts, settings);
        app.restore_prompt = None;
        app
    }

    pub fn from_creation_context(cc: &eframe::CreationContext<'_>) -> Self {
        let settings: Settings = cc.storage.and_then(|s| eframe::get_value(s, SETTINGS_KEY)).unwrap_or_default();
        let fonts = FontLibrary::new(ntg_fonts::Options::default());
        crate::install_ui_fallback_fonts(&cc.egui_ctx, &fonts);
        let check = settings.check_updates;
        let mut app = Self::new(fonts, settings);
        if check {
            app.updater.check(cc.egui_ctx.clone());
        }
        app
    }

    fn notify(&mut self, msg: impl Into<String>) {
        self.status = Some((msg.into(), Instant::now()));
    }

    pub fn is_dirty(&self) -> bool {
        serde_json::to_string(&self.project).map(|j| j != self.saved_json).unwrap_or(true)
    }

    pub fn total_seconds(&self) -> f64 {
        self.project.export.duration.max(self.project.rundown.total_seconds())
    }

    // ------------------------------------------------------------ files

    pub fn new_project(&mut self) {
        self.load_project(ntg_core::presets::ntv_project(), None);
    }

    fn load_project(&mut self, p: Project, path: Option<PathBuf>) {
        let json = serde_json::to_string(&p).expect("serializes");
        self.project = p;
        self.path = path;
        self.saved_json = json.clone();
        self.history = History::new(json);
        self.selected_config = 0;
        self.tl.selected_key = None;
        self.transition_key = None;
        self.playhead = 0.0;
    }

    pub fn open_path(&mut self, path: &Path) -> Result<(), String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("Couldn't open {}: {e}", path.display()))?;
        let p = Project::from_json(&text).map_err(|e| e.to_string())?;
        self.load_project(p, Some(path.to_path_buf()));
        self.remember_recent(path);
        Ok(())
    }

    fn remember_recent(&mut self, path: &Path) {
        let s = path.to_string_lossy().into_owned();
        self.settings.recent.retain(|r| r != &s);
        self.settings.recent.insert(0, s);
        self.settings.recent.truncate(MAX_RECENT);
    }

    pub fn save_to(&mut self, path: &Path) -> Result<(), String> {
        let json = self.project.to_json();
        let tmp = path.with_extension("ntproj.tmp");
        std::fs::write(&tmp, &json)
            .and_then(|_| std::fs::rename(&tmp, path))
            .map_err(|e| format!("Couldn't save {}: {e}", path.display()))?;
        self.saved_json = serde_json::to_string(&self.project).expect("serializes");
        self.path = Some(path.to_path_buf());
        self.remember_recent(path);
        if let Some(a) = autosave_path() {
            let _ = std::fs::remove_file(a);
        }
        Ok(())
    }

    fn save(&mut self, save_as: bool) {
        let path = if save_as || self.path.is_none() {
            rfd::FileDialog::new().add_filter("Ticker project", &["ntproj"]).set_file_name("ticker.ntproj").save_file()
        } else {
            self.path.clone()
        };
        if let Some(p) = path {
            match self.save_to(&p) {
                Ok(()) => self.notify(format!("Saved {}", p.display())),
                Err(e) => self.notify(e),
            }
        }
    }

    fn open_dialog(&mut self, path: Option<PathBuf>) {
        let path =
            path.or_else(|| rfd::FileDialog::new().add_filter("Ticker project", &["ntproj", "json"]).pick_file());
        if let Some(p) = path
            && let Err(e) = self.open_path(&p)
        {
            self.notify(e);
        }
    }

    fn request(&mut self, action: PendingAction) {
        if self.is_dirty() {
            self.confirm_discard = Some(action);
        } else {
            self.perform(action);
        }
    }

    fn perform(&mut self, action: PendingAction) {
        match action {
            PendingAction::New => self.new_project(),
            PendingAction::Open(p) => self.open_dialog(p),
        }
    }

    fn autosave(&mut self) {
        let secs = self.settings.autosave_seconds;
        if secs == 0 || self.last_autosave.elapsed() < Duration::from_secs(secs) {
            return;
        }
        self.last_autosave = Instant::now();
        if !self.is_dirty() {
            return;
        }
        if let Some(path) = autosave_path() {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, self.project.to_json());
        }
    }

    // ------------------------------------------------------------ undo

    /// Records the project into history once the user pauses editing.
    fn track_history(&mut self, ctx: &egui::Context) {
        let json = match serde_json::to_string(&self.project) {
            Ok(j) => j,
            Err(_) => return,
        };
        if json == self.history.current() {
            return;
        }
        let pointer_down = ctx.input(|i| i.pointer.any_down());
        let typing = ctx.egui_wants_keyboard_input();
        if pointer_down || (typing && self.last_edit.elapsed() < Duration::from_millis(700)) {
            if !pointer_down {
                // keep extending the typing burst
            }
            self.last_edit = Instant::now();
            ctx.request_repaint_after(Duration::from_millis(750));
            return;
        }
        self.history.push(json);
        self.last_edit = Instant::now();
    }

    pub fn undo(&mut self) {
        if let Ok(json) = serde_json::to_string(&self.project)
            && json != self.history.current()
        {
            self.history.push(json);
        }
        if let Some(s) = self.history.undo().map(str::to_string)
            && let Ok(p) = serde_json::from_str::<Project>(&s)
        {
            self.project = p;
            self.clamp_selection();
        }
    }

    pub fn redo(&mut self) {
        if let Some(s) = self.history.redo().map(str::to_string)
            && let Ok(p) = serde_json::from_str::<Project>(&s)
        {
            self.project = p;
            self.clamp_selection();
        }
    }

    fn clamp_selection(&mut self) {
        self.selected_config = self.selected_config.min(self.project.configs.len().saturating_sub(1));
        self.tl.selected_key = None;
        self.transition_key = None;
    }

    // ------------------------------------------------------------ input

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let cmd = Modifiers::COMMAND;
        let sc = |m: Modifiers, k: Key| KeyboardShortcut::new(m, k);
        if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd | Modifiers::SHIFT, Key::Z)))
            || ctx.input_mut(|i| i.consume_shortcut(&sc(cmd, Key::Y)))
        {
            self.redo();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd, Key::Z))) {
            self.undo();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd | Modifiers::SHIFT, Key::S))) {
            self.save(true);
        }
        if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd, Key::S))) {
            self.save(false);
        }
        if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd, Key::O))) {
            self.request(PendingAction::Open(None));
        }
        if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd, Key::N))) {
            self.request(PendingAction::New);
        }
        if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd, Key::E))) {
            self.export.open = true;
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let rate = self.project.export.rate;
        let fd = rate.frames_to_seconds(1);
        let total = self.total_seconds();
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::Space) {
                self.tl.playing = !self.tl.playing;
            }
            if i.consume_key(Modifiers::NONE, Key::K) {
                self.tl.playing = false;
            }
            if i.consume_key(Modifiers::NONE, Key::L) {
                self.tl.playing = true;
            }
            if i.consume_key(Modifiers::NONE, Key::J) {
                self.tl.playing = false;
                self.playhead = (self.playhead - 1.0).max(0.0);
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowLeft) {
                self.playhead = (self.playhead - fd).max(0.0);
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowRight) {
                self.playhead += fd;
            }
            if i.consume_key(Modifiers::SHIFT, Key::ArrowLeft) {
                self.playhead = (self.playhead - 1.0).max(0.0);
            }
            if i.consume_key(Modifiers::SHIFT, Key::ArrowRight) {
                self.playhead += 1.0;
            }
            if i.consume_key(Modifiers::NONE, Key::Home) {
                self.playhead = 0.0;
            }
            if i.consume_key(Modifiers::NONE, Key::End) {
                self.playhead = total;
            }
            if i.consume_key(Modifiers::NONE, Key::I) {
                let out = self.tl.in_out.map(|r| r.1).unwrap_or(total).max(self.playhead + fd);
                self.tl.in_out = Some((self.playhead, out));
            }
            if i.consume_key(Modifiers::NONE, Key::O) {
                let a = self.tl.in_out.map(|r| r.0).unwrap_or(0.0).min((self.playhead - fd).max(0.0));
                self.tl.in_out = Some((a, self.playhead));
            }
        });
        if ctx.input_mut(|i| {
            i.consume_key(Modifiers::NONE, Key::Delete) || i.consume_key(Modifiers::NONE, Key::Backspace)
        }) && let Some((prop, ki)) = self.tl.selected_key.take()
            && let Some(t) = self.project.tracks.iter_mut().find(|t| t.prop == prop)
        {
            t.track.remove(ki);
        }
    }

    fn advance_playhead(&mut self, ctx: &egui::Context) {
        if !self.tl.playing {
            return;
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.1) as f64;
        self.playhead += dt;
        let (start, end) = self.tl.in_out.unwrap_or((0.0, self.total_seconds()));
        if self.playhead >= end {
            if self.tl.looping {
                self.playhead = start;
            } else {
                self.playhead = end;
                self.tl.playing = false;
            }
        }
        ctx.request_repaint();
    }

    // ------------------------------------------------------------ panels

    fn menu(&mut self, ui: &mut Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("New").clicked() {
                    self.request(PendingAction::New);
                }
                if ui.button("Open…").clicked() {
                    self.request(PendingAction::Open(None));
                }
                ui.menu_button("Open recent", |ui| {
                    if self.settings.recent.is_empty() {
                        ui.label(RichText::new("Nothing yet").weak());
                    }
                    for r in self.settings.recent.clone() {
                        if ui.button(&r).clicked() {
                            self.request(PendingAction::Open(Some(PathBuf::from(r))));
                        }
                    }
                });
                ui.separator();
                if ui.button("Save").clicked() {
                    self.save(false);
                }
                if ui.button("Save as…").clicked() {
                    self.save(true);
                }
                ui.separator();
                if ui.button("Import theme…").clicked()
                    && let Some(p) = rfd::FileDialog::new().add_filter("Theme", &["ntheme", "json"]).pick_file()
                {
                    match std::fs::read_to_string(&p)
                        .map_err(|e| e.to_string())
                        .and_then(|t| serde_json::from_str::<Theme>(&t).map_err(|e| e.to_string()))
                    {
                        Ok(mut t) => {
                            t.sanitize();
                            self.project.theme = t;
                        }
                        Err(e) => self.notify(format!("That theme couldn't be read: {e}")),
                    }
                }
                if ui.button("Export theme…").clicked()
                    && let Some(p) = rfd::FileDialog::new()
                        .add_filter("Theme", &["ntheme"])
                        .set_file_name("theme.ntheme")
                        .save_file()
                {
                    let json = serde_json::to_string_pretty(&self.project.theme).unwrap_or_default();
                    if let Err(e) = std::fs::write(&p, json) {
                        self.notify(format!("Couldn't save the theme: {e}"));
                    }
                }
                ui.separator();
                if ui.button("Export video…").clicked() {
                    self.export.open = true;
                }
                if ui.button("Save frame as PNG…").clicked()
                    && let Some(p) = rfd::FileDialog::new().set_file_name("frame.png").save_file()
                {
                    match ntg_export::still(&self.project, self.renderer.fonts().fork(), self.playhead, &p) {
                        Ok(()) => self.notify(format!("Saved {}", p.display())),
                        Err(e) => self.notify(e.to_string()),
                    }
                }
                ui.separator();
                if ui.button("Settings…").clicked() {
                    self.settings_open = true;
                }
                if ui.button("Quit").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("Edit", |ui| {
                if ui.add_enabled(self.history.idx > 0, egui::Button::new("Undo")).clicked() {
                    self.undo();
                }
                if ui.add_enabled(self.history.idx + 1 < self.history.len(), egui::Button::new("Redo")).clicked() {
                    self.redo();
                }
            });
            ui.menu_button("View", |ui| {
                ui.checkbox(&mut self.settings.show_safe_areas, "Safe areas");
                ui.checkbox(&mut self.settings.transparency_grid, "Show transparency");
            });
            ui.menu_button("Help", |ui| {
                if ui.button("Check for updates").clicked() {
                    self.update_prompt = true;
                    self.updater.check(ui.ctx().clone());
                }
                if ui.button("About").clicked() {
                    self.about_open = true;
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let name = self
                    .path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Untitled".into());
                let dirty = if self.is_dirty() { " •" } else { "" };
                ui.label(RichText::new(format!("{name}{dirty}")).weak());
                if let Status::Available { version, .. } = &self.updater.status
                    && version != &self.settings.skipped_version
                    && ui.button(format!("Update to {version}")).clicked()
                {
                    self.update_prompt = true;
                }
            });
        });
    }

    fn left_panel(&mut self, ui: &mut Ui) {
        ui.heading("Configurations");
        let mut add_seg = None;
        let on_air_idx = ntg_core::timing::evaluate(&self.project, self.playhead).on_air;
        egui::ScrollArea::vertical().id_salt("cfgs").max_height(ui.available_height() * 0.45).show(ui, |ui| {
            for (i, c) in self.project.configs.iter().enumerate() {
                let on_air = on_air_idx == Some(i);
                let label = if on_air {
                    RichText::new(format!("{}  · on air", c.name)).color(Color32::from_rgb(110, 200, 120))
                } else {
                    RichText::new(&c.name)
                };
                let r = ui.selectable_label(self.selected_config == i, label);
                if r.clicked() {
                    self.selected_config = i;
                    self.tab = Tab::Content;
                }
                r.context_menu(|ui| {
                    if ui.button("Add to rundown").clicked() {
                        add_seg = Some(c.id.clone());
                    }
                });
            }
        });
        if let Some(id) = add_seg {
            self.project.rundown.segments.push(Segment { config: id, duration: 30.0, note: String::new() });
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("New").clicked() {
                let id = unique_id(&self.project, "config");
                self.project.configs.push(Configuration { id, name: "New configuration".into(), ..Default::default() });
                self.selected_config = self.project.configs.len() - 1;
            }
            if ui.button("Duplicate").clicked()
                && let Some(c) = self.project.configs.get(self.selected_config).cloned()
            {
                let id = unique_id(&self.project, &c.id);
                self.project.configs.push(Configuration { id, name: format!("{} copy", c.name), ..c });
                self.selected_config = self.project.configs.len() - 1;
            }
            let can_delete = self.project.configs.len() > 1;
            if ui.add_enabled(can_delete, egui::Button::new("Delete")).clicked() {
                let removed = self.project.configs.remove(self.selected_config);
                let fallback = self.project.configs[0].id.clone();
                for s in &mut self.project.rundown.segments {
                    if s.config == removed.id {
                        s.config = fallback.clone();
                    }
                }
                self.selected_config = self.selected_config.saturating_sub(1);
            }
            if ui.button("Add to rundown").clicked()
                && let Some(c) = self.project.configs.get(self.selected_config)
            {
                self.project.rundown.segments.push(Segment {
                    config: c.id.clone(),
                    duration: 30.0,
                    note: String::new(),
                });
            }
        });
        ui.separator();
        ui.heading("Rundown");
        ui.label(RichText::new("Set each segment's length here, or drag its end on the timeline. Guesses are fine: export in/loop/out clips if the real times aren't known.").weak().small());
        let rate = self.project.export.rate;
        let configs: Vec<(String, String)> =
            self.project.configs.iter().map(|c| (c.id.clone(), c.name.clone())).collect();
        let mut action: Option<(usize, i32)> = None;
        let mut start = 0.0;
        egui::ScrollArea::vertical().id_salt("rundown").show(ui, |ui| {
            let n = self.project.rundown.segments.len();
            for (i, s) in self.project.rundown.segments.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(6.0, 18.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 2.0, timeline::seg_color(i));
                    let name = configs.iter().find(|c| c.0 == s.config).map(|c| c.1.clone()).unwrap_or_default();
                    let r =
                        egui::ComboBox::from_id_salt(("seg", i)).selected_text(name).width(110.0).show_ui(ui, |ui| {
                            for (id, nm) in &configs {
                                ui.selectable_value(&mut s.config, id.clone(), nm);
                            }
                        });
                    crate::widgets::named(
                        r.response,
                        egui::Role::ComboBox,
                        &format!("Segment {} configuration", i + 1),
                    );
                    let r = timecode_field(ui, ("segd", i), &mut s.duration, rate, 100.0);
                    crate::widgets::named(r, egui::Role::TextInput, &format!("Segment {} duration", i + 1))
                        .on_hover_text(format!(
                            "Starts at {}",
                            ntg_core::timecode::format_timecode(rate.seconds_to_frames(start), rate)
                        ));
                    if ui.add_enabled(i > 0, egui::Button::new("Up").small()).clicked() {
                        action = Some((i, -1));
                    }
                    if ui.add_enabled(i + 1 < n, egui::Button::new("Down").small()).clicked() {
                        action = Some((i, 1));
                    }
                    if ui.add_enabled(n > 1, egui::Button::new("×").small()).on_hover_text("Remove").clicked() {
                        action = Some((i, 0));
                    }
                });
                start += s.duration;
            }
        });
        match action {
            Some((i, 0)) => {
                self.project.rundown.segments.remove(i);
            }
            Some((i, d)) => {
                let j = (i as i32 + d) as usize;
                self.project.rundown.segments.swap(i, j);
            }
            None => {}
        }
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.project.rundown.intro, "Animate in at start");
            ui.checkbox(&mut self.project.rundown.outro, "Animate out at end");
        });
        let total = self.project.rundown.total_seconds();
        ui.label(format!("Total {}", ntg_core::timecode::format_timecode(rate.seconds_to_frames(total), rate)));
    }

    fn right_panel(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tab, Tab::Content, "Content");
            ui.selectable_value(&mut self.tab, Tab::Look, "Look");
            ui.selectable_value(&mut self.tab, Tab::Motion, "Motion");
        });
        ui.separator();
        let mut status = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.tab {
            Tab::Content => inspector::content(ui, &mut self.project, self.selected_config),
            Tab::Look => inspector::look(ui, &mut self.project, self.renderer.fonts(), &mut self.picker, &mut status),
            Tab::Motion => inspector::motion(ui, &mut self.project, &mut self.transition_key),
        });
        if let Some(s) = status {
            self.notify(s);
        }
    }

    fn bottom_panel(&mut self, ui: &mut Ui) {
        let total = self.total_seconds();
        if timeline::transport(ui, &mut self.project, &mut self.tl, &mut self.playhead, total) {
            self.last_edit = Instant::now();
        }
        ui.separator();
        ui.horizontal_top(|ui| {
            let w = (ui.available_width() - 340.0).max(200.0);
            ui.allocate_ui(Vec2::new(w, ui.available_height()), |ui| {
                egui::ScrollArea::vertical().id_salt("tl").show(ui, |ui| {
                    let (_, sel) = timeline::timeline(ui, &mut self.project, &mut self.tl, &mut self.playhead, total);
                    if let Some(c) = sel {
                        self.selected_config = c;
                    }
                });
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width(320.0);
                egui::ScrollArea::vertical().id_salt("keyed").show(ui, |ui| {
                    timeline::key_editor(ui, &mut self.project, &mut self.tl);
                });
            });
        });
    }

    fn preview(&mut self, ui: &mut Ui) {
        let avail = ui.available_rect_before_wrap();
        let (ew, eh) = (self.project.export.width.max(1) as f32, self.project.export.height.max(1) as f32);
        let scale = ((avail.width() - 16.0) / ew).min((avail.height() - 16.0) / eh).max(0.01);
        let size = Vec2::new(ew * scale, eh * scale);
        let rect = Rect::from_center_size(avail.center(), size);
        let ppp = ui.ctx().pixels_per_point();
        let pw = ((size.x * ppp).round() as u32).clamp(16, self.project.export.width.max(16));
        let ph = ((size.y * ppp).round() as u32).clamp(16, self.project.export.height.max(16));
        let grid = self.settings.transparency_grid;

        let json = serde_json::to_string(&self.project).unwrap_or_default();
        let mut h = DefaultHasher::new();
        hash_str(&json).hash(&mut h);
        self.project.export.rate.seconds_to_frames(self.playhead).hash(&mut h);
        ((self.playhead * 1000.0) as i64).hash(&mut h);
        (pw, ph, grid, self.renderer.fonts().generation()).hash(&mut h);
        let key = h.finish();
        if key != self.preview_key || self.preview.is_none() {
            let pm = self.renderer.render(
                &self.project,
                self.playhead,
                &FrameOptions { width: pw, height: ph, preview: !grid, background: None },
            );
            let img = egui::ColorImage::from_rgba_premultiplied([pw as usize, ph as usize], pm.data());
            match &mut self.preview {
                Some(t) => t.set(img, TextureOptions::LINEAR),
                None => self.preview = Some(ui.ctx().load_texture("preview", img, TextureOptions::LINEAR)),
            }
            self.preview_key = key;
        }
        let painter = ui.painter_at(avail);
        if grid {
            checkerboard(&painter, rect);
        }
        if let Some(t) = &self.preview {
            painter.image(t.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        if self.settings.show_safe_areas {
            for (k, c) in [
                (0.9, Color32::from_rgba_unmultiplied(255, 255, 255, 90)),
                (0.8, Color32::from_rgba_unmultiplied(255, 220, 0, 110)),
            ] {
                painter.rect_stroke(
                    Rect::from_center_size(rect.center(), rect.size() * k),
                    0.0,
                    Stroke::new(1.0, c),
                    egui::StrokeKind::Inside,
                );
            }
        }
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
            egui::StrokeKind::Outside,
        );
        ui.allocate_rect(avail, egui::Sense::hover());
    }

    // ------------------------------------------------------------ windows

    fn windows(&mut self, ctx: &egui::Context) {
        // Font picker
        let current = {
            let target = self.picker.target.clone();
            let mut spec = None;
            if target == "Season text" {
                if let LogoSource::Builtin(b) = &self.project.theme.logo.source {
                    spec = Some(b.season_font.clone());
                }
            } else {
                for (label, ts) in fonts_ui::text_roles(&mut self.project.theme) {
                    if label == target {
                        spec = Some(ts.font.clone());
                    }
                }
            }
            spec.unwrap_or_default()
        };
        if let Choice::Pick(target, spec) = self.picker.show(ctx, self.renderer.fonts(), &current) {
            if target == "Season text" {
                if let LogoSource::Builtin(b) = &mut self.project.theme.logo.source {
                    b.season_font = spec;
                }
            } else {
                for (label, ts) in fonts_ui::text_roles(&mut self.project.theme) {
                    if label == target {
                        ts.font = spec.clone();
                    }
                }
            }
        }

        let in_out = self.tl.in_out;
        let ffmpeg = self.ffmpeg.clone();
        self.export.show(ctx, &mut self.project, self.renderer.fonts(), ffmpeg, in_out);

        if self.settings_open {
            let mut open = true;
            egui::Window::new("Settings").open(&mut open).collapsible(false).show(ctx, |ui| {
                egui::Grid::new("settings").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label("ffmpeg");
                    ui.horizontal(|ui| {
                        let r = ui.add(
                            egui::TextEdit::singleline(&mut self.settings.ffmpeg_path)
                                .hint_text("Found automatically")
                                .desired_width(240.0),
                        );
                        if ui.button("Browse…").clicked()
                            && let Some(p) = rfd::FileDialog::new().pick_file()
                        {
                            self.settings.ffmpeg_path = p.to_string_lossy().into_owned();
                        }
                        if r.changed() || ui.button("Re-check").clicked() {
                            self.ffmpeg = ntg_export::ffmpeg::locate(
                                (!self.settings.ffmpeg_path.is_empty()).then(|| Path::new(&self.settings.ffmpeg_path)),
                            );
                        }
                    });
                    ui.end_row();
                    ui.label("");
                    ui.label(match &self.ffmpeg {
                        Some(p) => RichText::new(format!("Using {}", p.display())).weak().small(),
                        None => RichText::new("Not found. PNG sequences still work.")
                            .small()
                            .color(ui.visuals().warn_fg_color),
                    });
                    ui.end_row();
                    let lbl2 = ui.label("Updates").id;
                    ui.checkbox(&mut self.settings.check_updates, "Check when the app starts").labelled_by(lbl2);
                    ui.end_row();
                    let lbl3 = ui.label("Autosave every").id;
                    ui.add(egui::DragValue::new(&mut self.settings.autosave_seconds).range(0..=3600).suffix(" s"))
                        .labelled_by(lbl3);
                    ui.end_row();
                    ui.label("Font cache");
                    ui.label(
                        RichText::new(
                            self.renderer
                                .fonts()
                                .cache_dir()
                                .map(|d| d.display().to_string())
                                .unwrap_or_else(|| "Unavailable".into()),
                        )
                        .weak()
                        .small(),
                    );
                    ui.end_row();
                });
            });
            self.settings_open = open;
        }

        if self.about_open {
            let mut open = true;
            egui::Window::new("About").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                ui.heading("News Ticker Generator");
                ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                ui.label("Broadcast ticker graphics with alpha export.");
                ui.hyperlink_to("Source code and releases", format!("https://github.com/{}", updater::REPO));
                ui.separator();
                ui.label(RichText::new("Licensed under MIT or Apache-2.0. Bundled fonts (Oswald, Roboto Condensed, Fredoka) are under the SIL Open Font License 1.1.").small());
                egui::CollapsingHeader::new("Font licenses").show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                        for (name, text) in ntg_fonts::BUNDLED_LICENSES {
                            ui.label(RichText::new(*name).strong());
                            ui.label(RichText::new(*text).small().monospace());
                        }
                    });
                });
            });
            self.about_open = open;
        }

        if self.update_prompt {
            let mut open = true;
            egui::Window::new("Updates").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| match self
                .updater
                .status
                .clone()
            {
                Status::Idle | Status::Checking => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Checking…");
                    });
                }
                Status::UpToDate => {
                    ui.label(format!("You're on the latest version ({}).", env!("CARGO_PKG_VERSION")));
                }
                Status::Available { version, notes, can_install } => {
                    ui.label(
                        RichText::new(format!(
                            "Version {version} is available (you have {}).",
                            env!("CARGO_PKG_VERSION")
                        ))
                        .strong(),
                    );
                    if !notes.trim().is_empty() {
                        egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                            ui.label(notes);
                        });
                    }
                    ui.horizontal(|ui| {
                        if can_install {
                            if ui.button("Install and restart").clicked() {
                                self.updater.install(ui.ctx().clone());
                            }
                        } else {
                            ui.hyperlink_to("Download from the release page", updater::RELEASES_URL);
                        }
                        if ui.button("Later").clicked() {
                            self.update_prompt = false;
                        }
                        if ui.button("Skip this version").clicked() {
                            self.settings.skipped_version = version.clone();
                            self.update_prompt = false;
                        }
                    });
                }
                Status::Downloading { received, total } => {
                    let frac = total.map(|t| received as f32 / t.max(1) as f32).unwrap_or(0.0);
                    ui.add(egui::ProgressBar::new(frac).text(format!("{:.1} MB", received as f64 / 1e6)));
                }
                Status::Installed => {
                    ui.label("The update is installed.");
                    if ui.button("Restart now").clicked() {
                        if self.is_dirty()
                            && let Some(a) = autosave_path()
                        {
                            let _ = std::fs::create_dir_all(a.parent().unwrap_or(Path::new(".")));
                            let _ = std::fs::write(a, self.project.to_json());
                        }
                        updater::restart();
                    }
                }
                Status::Failed(e) => {
                    ui.label(RichText::new(e).color(ui.visuals().warn_fg_color));
                    ui.hyperlink_to("Open the release page", updater::RELEASES_URL);
                }
            });
            if !open {
                self.update_prompt = false;
            }
        }

        if let Some(path) = self.restore_prompt.clone() {
            egui::Modal::new(egui::Id::unique("restore")).show(ctx, |ui| {
                ui.heading("Restore unsaved work?");
                ui.label("The app closed with changes that weren't saved.");
                ui.horizontal(|ui| {
                    if ui.button("Restore").clicked() {
                        match std::fs::read_to_string(&path)
                            .map_err(|e| e.to_string())
                            .and_then(|t| Project::from_json(&t).map_err(|e| e.to_string()))
                        {
                            Ok(p) => {
                                self.load_project(p, None);
                                self.saved_json.clear(); // still unsaved
                            }
                            Err(e) => self.notify(format!("The autosave couldn't be read: {e}")),
                        }
                        self.restore_prompt = None;
                    }
                    if ui.button("Discard").clicked() {
                        let _ = std::fs::remove_file(&path);
                        self.restore_prompt = None;
                    }
                });
            });
        }

        if let Some(action) = self.confirm_discard.clone() {
            egui::Modal::new(egui::Id::unique("discard")).show(ctx, |ui| {
                ui.heading("Discard unsaved changes?");
                ui.horizontal(|ui| {
                    if ui.button("Save first").clicked() {
                        self.save(false);
                        if !self.is_dirty() {
                            self.confirm_discard = None;
                            self.perform(action.clone());
                        }
                    }
                    if ui.button("Discard").clicked() {
                        self.confirm_discard = None;
                        self.perform(action.clone());
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm_discard = None;
                    }
                });
            });
        }

        if self.confirm_close {
            egui::Modal::new(egui::Id::unique("close")).show(ctx, |ui| {
                let exporting = self.export.is_running();
                ui.heading(if exporting { "An export is running" } else { "Quit without saving?" });
                ui.horizontal(|ui| {
                    if !exporting && ui.button("Save and quit").clicked() {
                        self.save(false);
                        if !self.is_dirty() {
                            self.allowed_close = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                    if ui.button(if exporting { "Cancel export and quit" } else { "Quit" }).clicked() {
                        self.export.cancel();
                        self.allowed_close = true;
                        if let Some(a) = autosave_path() {
                            let _ = std::fs::remove_file(a);
                        }
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if ui.button("Keep working").clicked() {
                        self.confirm_close = false;
                    }
                });
            });
        }
    }

    /// One UI pass. Public so tests can drive it without a window.
    pub fn frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if self.picker.poll(self.renderer.fonts_mut()) {
            self.preview_key = 0;
        }
        self.export.poll();
        if self.updater.poll()
            && let Status::Available { version, .. } = &self.updater.status
            && version != &self.settings.skipped_version
        {
            self.update_prompt = true;
        }
        if ctx.input(|i| i.viewport().close_requested())
            && !self.allowed_close
            && (self.is_dirty() || self.export.is_running())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_close = true;
        }
        self.shortcuts(&ctx);
        self.advance_playhead(&ctx);

        egui::Panel::top("menu").show(ui, |ui| self.menu(ui));
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some((msg, at)) = &self.status
                    && at.elapsed() < Duration::from_secs(8)
                {
                    ui.label(msg);
                }
                if self.export.is_running() {
                    ui.spinner();
                    ui.label("Exporting…");
                    if ui.small_button("Show").clicked() {
                        self.export.open = true;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let e = &self.project.export;
                    ui.label(
                        RichText::new(format!("{}×{} · {} · {}", e.width, e.height, e.rate, e.format.label()))
                            .weak()
                            .small(),
                    );
                    if ui.small_button("Export…").clicked() {
                        self.export.open = true;
                    }
                });
            });
        });
        egui::Panel::bottom("timeline")
            .resizable(true)
            .default_size(250.0)
            .min_size(140.0)
            .show(ui, |ui| self.bottom_panel(ui));
        egui::Panel::left("left")
            .resizable(true)
            .default_size(300.0)
            .min_size(220.0)
            .show(ui, |ui| self.left_panel(ui));
        egui::Panel::right("right")
            .resizable(true)
            .default_size(400.0)
            .min_size(300.0)
            .show(ui, |ui| self.right_panel(ui));
        egui::CentralPanel::default().show(ui, |ui| self.preview(ui));

        self.windows(&ctx);
        self.track_history(&ctx);
        self.autosave();
    }
}

fn unique_id(p: &Project, base: &str) -> String {
    let base: String = base.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    let base = if base.is_empty() { "config".to_string() } else { base };
    (1..).map(|i| format!("{base}-{i}")).find(|id| p.config(id).is_none()).expect("ids are unbounded")
}

fn checkerboard(p: &egui::Painter, rect: Rect) {
    let s = 12.0;
    p.rect_filled(rect, 0.0, Color32::from_gray(200));
    let cols = (rect.width() / s).ceil() as i32;
    let rows = (rect.height() / s).ceil() as i32;
    for y in 0..rows {
        for x in 0..cols {
            if (x + y) % 2 == 0 {
                let r = Rect::from_min_size(rect.min + Vec2::new(x as f32 * s, y as f32 * s), Vec2::splat(s))
                    .intersect(rect);
                p.rect_filled(r, 0.0, Color32::from_gray(150));
            }
        }
    }
}

impl eframe::App for TickerApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, SETTINGS_KEY, &self.settings);
    }

    fn auto_save_interval(&self) -> Duration {
        Duration::from_secs(30)
    }
}
