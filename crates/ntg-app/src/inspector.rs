//! Right-hand inspector: Content (the selected configuration), Look (theme)
//! and Motion (timing and transitions).

use crate::fonts_ui::{self, FontPicker};
use crate::widgets::{color_field, easing_editor, num, optional_color};
use base64::Engine as _;
use egui::{RichText, Ui};
use ntg_core::model::*;
use ntg_core::parse::SubStyle;
use ntg_fonts::FontLibrary;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Content,
    Look,
    Motion,
}

fn section(ui: &mut Ui, title: &str, open: bool, body: impl FnOnce(&mut Ui)) {
    egui::CollapsingHeader::new(RichText::new(title).strong()).default_open(open).show(ui, body);
}

fn grid(ui: &mut Ui, id: &str, body: impl FnOnce(&mut Ui)) {
    egui::Grid::new(id).num_columns(2).spacing([10.0, 6.0]).min_col_width(110.0).show(ui, body);
}

fn multiline(ui: &mut Ui, text: &mut String, hint: &str, rows: usize) {
    ui.add(
        egui::TextEdit::multiline(text)
            .hint_text(hint)
            .desired_rows(rows)
            .desired_width(f32::INFINITY)
            .font(egui::TextStyle::Monospace),
    );
}

pub fn content(ui: &mut Ui, p: &mut Project, sel: usize) {
    let Some(c) = p.configs.get_mut(sel) else {
        ui.label("Select a configuration on the left.");
        return;
    };
    grid(ui, "cfg_basic", |ui| {
        let lbl1 = ui.label("Name").id;
        ui.text_edit_singleline(&mut c.name).labelled_by(lbl1);
        ui.end_row();
        let lbl2 = ui.label("Header").id;
        egui::ComboBox::from_id_salt("mode")
            .selected_text(c.mode.label())
            .show_ui(ui, |ui| {
                for m in HeaderMode::ALL {
                    ui.selectable_value(&mut c.mode, m, m.label());
                }
            })
            .response
            .labelled_by(lbl2);
        ui.end_row();
        let lbl3 = ui.label("Tone").id;
        egui::ComboBox::from_id_salt("tone")
            .selected_text(c.tone.label())
            .show_ui(ui, |ui| {
                for t in Tone::ALL {
                    ui.selectable_value(&mut c.tone, t, t.label());
                }
            })
            .response
            .labelled_by(lbl3);
        ui.end_row();
        let lbl4 = ui.label("Tab").id;
        ui.text_edit_singleline(&mut c.tab).labelled_by(lbl4);
        ui.end_row();
    });

    match c.mode {
        HeaderMode::Headline | HeaderMode::Chip => {
            section(ui, "Headlines", true, |ui| {
                ui.label(
                    RichText::new(
                        "One per line:  Tab | Headline | Subline.  Write the subline as Name / Role for a byline.",
                    )
                    .weak()
                    .small(),
                );
                multiline(ui, &mut c.queue, "Campus News | Your headline | Optional subline", 6);
                grid(ui, "sub_style", |ui| {
                    let lbl5 = ui.label("Subline style").id;
                    egui::ComboBox::from_id_salt("sub")
                        .selected_text(match c.sub_style {
                            SubStyle::Auto => "Automatic",
                            SubStyle::Text => "Always text",
                            SubStyle::Byline => "Always byline",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut c.sub_style, SubStyle::Auto, "Automatic");
                            ui.selectable_value(&mut c.sub_style, SubStyle::Text, "Always text");
                            ui.selectable_value(&mut c.sub_style, SubStyle::Byline, "Always byline");
                        })
                        .response
                        .labelled_by(lbl5);
                    ui.end_row();
                });
            });
        }
        HeaderMode::Speakers => {
            section(ui, "Speakers", true, |ui| {
                ui.label(RichText::new("One per line (up to 4):  Name | Role").weak().small());
                multiline(ui, &mut c.speakers, "Alex | Current Events Host", 4);
                grid(ui, "spk", |ui| {
                    ui.label("Highlight");
                    let label = match c.active_speaker {
                        ActiveSpeaker::Cycle => "Take turns".to_string(),
                        ActiveSpeaker::All => "Everyone".to_string(),
                        ActiveSpeaker::Fixed(i) => format!("Speaker {}", i + 1),
                    };
                    egui::ComboBox::from_id_salt("active").selected_text(label).show_ui(ui, |ui| {
                        ui.selectable_value(&mut c.active_speaker, ActiveSpeaker::Cycle, "Take turns");
                        ui.selectable_value(&mut c.active_speaker, ActiveSpeaker::All, "Everyone");
                        for i in 0..4u8 {
                            ui.selectable_value(
                                &mut c.active_speaker,
                                ActiveSpeaker::Fixed(i),
                                format!("Speaker {}", i + 1),
                            );
                        }
                    });
                    ui.end_row();
                    let lbl7 = ui.label("Location").id;
                    ui.add(egui::TextEdit::singleline(&mut c.location).hint_text("Leave empty to hide"))
                        .labelled_by(lbl7);
                    ui.end_row();
                    let lbl8 = ui.label("Location label").id;
                    ui.text_edit_singleline(&mut c.location_label).labelled_by(lbl8);
                    ui.end_row();
                });
            });
        }
        HeaderMode::None => {}
    }

    section(ui, "Bug", true, |ui| {
        grid(ui, "bug", |ui| {
            let lbl9 = ui.label("Show").id;
            ui.checkbox(&mut c.bug.show, "").labelled_by(lbl9);
            ui.end_row();
            ui.label("Tag");
            ui.horizontal(|ui| {
                let r = ui.checkbox(&mut c.bug.show_tag, "");
                crate::widgets::named(r, egui::Role::CheckBox, "Show tag");
                let r = ui.add_enabled(c.bug.show_tag, egui::TextEdit::singleline(&mut c.bug.tag).desired_width(100.0));
                crate::widgets::named(r, egui::Role::TextInput, "Tag text");
                ui.checkbox(&mut c.bug.pulse, "Pulsing dot");
            });
            ui.end_row();
            let lbl11 = ui.label("Logo").id;
            egui::ComboBox::from_id_salt("logo_mode")
                .selected_text(c.bug.logo.label())
                .show_ui(ui, |ui| {
                    for m in LogoMode::ALL {
                        ui.selectable_value(&mut c.bug.logo, m, m.label());
                    }
                })
                .response
                .labelled_by(lbl11);
            ui.end_row();
        });
        ui.label(RichText::new("Info line, one entry per line").weak().small());
        multiline(ui, &mut c.bug.info, "TODAY 74°F", 3);
    });

    section(ui, "Crawl", true, |ui| {
        grid(ui, "crawl", |ui| {
            let lbl12 = ui.label("Show").id;
            ui.checkbox(&mut c.crawl.show, "").labelled_by(lbl12);
            ui.end_row();
            let lbl13 = ui.label("Tag").id;
            ui.add(egui::TextEdit::singleline(&mut c.crawl.tag).hint_text("Leave empty to hide")).labelled_by(lbl13);
            ui.end_row();
        });
        ui.label(RichText::new("Items, one per line").weak().small());
        multiline(ui, &mut c.crawl.items, "Crawl item", 6);
    });

    section(ui, "Timing and preview", false, |ui| {
        grid(ui, "cfg_misc", |ui| {
            ui.label("Hold time");
            ui.horizontal(|ui| {
                let mut custom = c.hold_seconds.is_some();
                if ui.checkbox(&mut custom, "Override").changed() {
                    c.hold_seconds = custom.then_some(p.theme.motion.hold_seconds);
                }
                if let Some(h) = c.hold_seconds.as_mut() {
                    ui.add(egui::DragValue::new(h).range(0.0..=600.0).speed(0.1).suffix(" s"));
                }
            });
            ui.end_row();
            let lbl15 = ui.label("Preview label").id;
            ui.text_edit_singleline(&mut c.preview_label).labelled_by(lbl15);
            ui.end_row();
        });
    });
}

fn text_style_row(ui: &mut Ui, label: &str, ts: &mut TextStyle, fonts: &FontLibrary, picker: &mut FontPicker) {
    ui.label(label);
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            if ui.button(&ts.font.family).on_hover_text("Choose font").clicked() {
                picker.open_for(label);
            }
            fonts_ui::weight_combo(ui, fonts, &mut ts.font, &format!("w_{label}"));
        });
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut ts.size).range(4.0..=400.0).speed(0.25).suffix(" px"));
            ui.add(
                egui::DragValue::new(&mut ts.tracking)
                    .range(-0.5..=1.0)
                    .speed(0.002)
                    .prefix("tracking ")
                    .max_decimals(3),
            );
            ui.checkbox(&mut ts.font.italic, "Italic");
        });
        if let Some(n) = fonts_ui::missing_note(fonts, &ts.font) {
            ui.label(RichText::new(n).small().color(ui.visuals().warn_fg_color));
        }
    });
    ui.end_row();
}

pub fn look(ui: &mut Ui, p: &mut Project, fonts: &FontLibrary, picker: &mut FontPicker, status: &mut Option<String>) {
    let t = &mut p.theme;
    section(ui, "Colors", true, |ui| {
        grid(ui, "palette", |ui| {
            ui.label("Primary");
            crate::widgets::color_field_named(ui, "Primary", &mut t.palette.primary);
            ui.end_row();
            ui.label("Secondary");
            crate::widgets::color_field_named(ui, "Secondary", &mut t.palette.secondary);
            ui.end_row();
            ui.label("Light");
            crate::widgets::color_field_named(ui, "Light", &mut t.palette.light);
            ui.end_row();
            ui.label("Preview background");
            crate::widgets::color_field_named(ui, "Preview background", &mut t.palette.preview_bg);
            ui.end_row();
        });
        egui::CollapsingHeader::new("Individual colors").show(ui, |ui| {
            ui.label(RichText::new("Override any single color. Unchecked colors follow the palette.").weak().small());
            let resolved = t.colors(Tone::Standard);
            let fallbacks = [
                resolved.tab_bg,
                resolved.tab_fg,
                resolved.tab_edge,
                resolved.panel_bg,
                resolved.panel_fg,
                resolved.panel_edge,
                resolved.wipe,
                resolved.wipe_edge,
                resolved.byline_divider,
                resolved.speaker_active_bg,
                resolved.speaker_active_fg,
                resolved.speaker_divider,
                resolved.location_bg,
                resolved.location_fg,
                resolved.bug_tag_bg,
                resolved.bug_tag_fg,
                resolved.bug_tag_edge,
                resolved.bug_box_bg,
                resolved.bug_box_edge,
                resolved.bug_info_fg,
                resolved.logo_chip_bg,
                resolved.logo_chip_fg,
                resolved.crawl_bg,
                resolved.crawl_fg,
                resolved.crawl_separator,
                resolved.crawl_tag_bg,
                resolved.crawl_tag_fg,
                resolved.crawl_edge,
            ];
            for ((label, slot), fb) in t.overrides.fields_mut().into_iter().zip(fallbacks) {
                optional_color(ui, label, slot, fb);
            }
        });
    });

    section(ui, "Type", true, |ui| {
        let mut upper = t.layout.uppercase;
        if ui.checkbox(&mut upper, "Uppercase").changed() {
            t.layout.uppercase = upper;
        }
        grid(ui, "type", |ui| {
            for (label, ts) in fonts_ui::text_roles(t) {
                text_style_row(ui, label, ts, fonts, picker);
            }
        });
    });

    section(ui, "Layout", false, |ui| {
        grid(ui, "layout", |ui| {
            let l = &mut t.layout;
            num(ui, "Scale", &mut l.scale, 0.1..=4.0, 0.01, "×");
            num(ui, "Side margin", &mut l.margin_x, -500.0..=1500.0, 1.0, " px");
            num(ui, "Bottom margin", &mut l.margin_bottom, -500.0..=1500.0, 1.0, " px");
            num(ui, "Row gap", &mut l.row_gap, -100.0..=200.0, 0.5, " px");
            num(ui, "Column gap", &mut l.column_gap, -100.0..=200.0, 0.5, " px");
            num(ui, "Corner radius", &mut l.radius, 0.0..=100.0, 0.5, " px");
            let lbl20 = ui.label("Edge lines").id;
            ui.checkbox(&mut l.edges, "").labelled_by(lbl20);
            ui.end_row();
            num(ui, "Bottom edge", &mut l.edge_px, 0.0..=40.0, 0.25, " px");
            num(ui, "Tab edge", &mut l.tab_edge_px, 0.0..=40.0, 0.25, " px");
        });
    });

    section(ui, "Header sizes", false, |ui| {
        grid(ui, "hdr", |ui| {
            let h = &mut t.header;
            num(ui, "Tab height", &mut h.tab_height, 10.0..=200.0, 0.5, " px");
            num(ui, "Tab padding", &mut h.tab_pad_x, 0.0..=100.0, 0.5, " px");
            num(ui, "Tab max width", &mut h.tab_max_width, 50.0..=4000.0, 1.0, " px");
            num(ui, "Panel min height", &mut h.panel_min_height, 20.0..=600.0, 1.0, " px");
            num(ui, "Panel padding", &mut h.panel_pad_x, 0.0..=200.0, 0.5, " px");
            num(ui, "Smallest headline", &mut h.headline_min, 6.0..=200.0, 0.5, " px");
            num(ui, "Smaller with subline", &mut h.with_sub_reduction, 0.0..=100.0, 0.5, " px");
            num(ui, "Speaker padding", &mut h.speaker_pad_x, 0.0..=200.0, 0.5, " px");
            num(ui, "Speaker divider", &mut h.speaker_divider_px, 0.0..=40.0, 0.25, " px");
            num(ui, "Location width", &mut h.location_width, 100.0..=1500.0, 1.0, " px");
            let lbl21 = ui.label("Equalizer").id;
            ui.checkbox(&mut h.equalizer, "").labelled_by(lbl21);
            ui.end_row();
        });
    });

    section(ui, "Bug sizes", false, |ui| {
        grid(ui, "bugsz", |ui| {
            let b = &mut t.bug;
            num(ui, "Width", &mut b.width, 40.0..=800.0, 1.0, " px");
            num(ui, "Tag height", &mut b.tag_height, 0.0..=200.0, 0.5, " px");
            num(ui, "Box height", &mut b.box_height, 0.0..=600.0, 1.0, " px");
            num(ui, "Logo size", &mut b.logo_size, 0.0..=600.0, 1.0, " px");
            num(ui, "Logo size (no info)", &mut b.logo_size_alone, 0.0..=600.0, 1.0, " px");
            num(ui, "Info row height", &mut b.info_row_height, 6.0..=200.0, 0.5, " px");
            num(ui, "Live dot", &mut b.pulse_dot, 0.0..=80.0, 0.5, " px");
        });
    });

    section(ui, "Crawl look", false, |ui| {
        grid(ui, "crawlsz", |ui| {
            let c = &mut t.crawl;
            num(ui, "Height (× text)", &mut c.height_ratio, 0.8..=6.0, 0.01, "");
            num(ui, "Item spacing", &mut c.item_gap, 0.0..=400.0, 0.5, " px");
            let lbl22 = ui.label("Separator").id;
            egui::ComboBox::from_id_salt("sep")
                .selected_text(c.separator.label())
                .show_ui(ui, |ui| {
                    for s in SeparatorShape::ALL {
                        ui.selectable_value(&mut c.separator, s, s.label());
                    }
                })
                .response
                .labelled_by(lbl22);
            ui.end_row();
            num(ui, "Separator size", &mut c.separator_size, 0.0..=100.0, 0.5, " px");
            num(ui, "Tag min width", &mut c.tag_min_width, 0.0..=1000.0, 1.0, " px");
            num(ui, "Tag padding", &mut c.tag_pad_x, 0.0..=200.0, 0.5, " px");
        });
    });

    section(ui, "Logo", false, |ui| {
        grid(ui, "logo", |ui| {
            let lbl23 = ui.label("Text logo / chip").id;
            ui.text_edit_singleline(&mut t.logo.chip_text).labelled_by(lbl23);
            ui.end_row();
        });
        ui.horizontal(|ui| {
            if ui.button("Use built-in badge").clicked() && !matches!(t.logo.source, LogoSource::Builtin(_)) {
                t.logo.source = LogoSource::Builtin(BuiltinLogo::default());
            }
            if ui.button("Import SVG, PNG or JPEG…").clicked()
                && let Some(path) =
                    rfd::FileDialog::new().add_filter("Logo", &["svg", "png", "jpg", "jpeg"]).pick_file()
            {
                match import_logo(&path) {
                    Ok(src) => t.logo.source = src,
                    Err(e) => *status = Some(e),
                }
            }
        });
        match &mut t.logo.source {
            LogoSource::Builtin(b) => {
                grid(ui, "builtin", |ui| {
                    ui.label("Letters");
                    crate::widgets::color_field_named(ui, "Letters", &mut b.letters);
                    ui.end_row();
                    ui.label("Shadow");
                    ui.horizontal(|ui| {
                        color_field(ui, &mut b.shadow);
                        ui.add(egui::Slider::new(&mut b.shadow_opacity, 0.0..=1.0).text("opacity"));
                    });
                    ui.end_row();
                    ui.label("Season text");
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut b.show_season, "");
                        ui.add_enabled(
                            b.show_season,
                            egui::TextEdit::singleline(&mut b.season_text).desired_width(120.0),
                        );
                    });
                    ui.end_row();
                    ui.label("Season font");
                    ui.horizontal(|ui| {
                        if ui.button(&b.season_font.family).clicked() {
                            picker.open_for("Season text");
                        }
                        fonts_ui::weight_combo(ui, fonts, &mut b.season_font, "season_w");
                    });
                    ui.end_row();
                });
                ui.label(RichText::new("Gradient").weak());
                let mut remove = None;
                for (i, (off, c)) in b.gradient.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(off).range(0.0..=1.0).speed(0.005).max_decimals(3));
                        color_field(ui, c);
                        if ui.small_button("Remove").clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = remove {
                    b.gradient.remove(i);
                }
                if ui.small_button("Add stop").clicked() {
                    let last = b.gradient.last().map(|g| g.1).unwrap_or(ntg_core::Rgba::WHITE);
                    b.gradient.push((1.0, last));
                }
            }
            LogoSource::Svg { name, .. } | LogoSource::Image { name, .. } => {
                ui.label(format!("Using {name}"));
            }
        }
    });
}

pub fn import_logo(path: &std::path::Path) -> Result<LogoSource, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if meta.len() > 20 * 1024 * 1024 {
        return Err("That file is over 20 MB; use a smaller logo.".into());
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext == "svg" {
        let data = std::fs::read_to_string(path).map_err(|e| format!("Couldn't read {name}: {e}"))?;
        if !data.contains("<svg") {
            return Err(format!("{name} doesn't look like an SVG file."));
        }
        Ok(LogoSource::Svg { name, data })
    } else {
        let bytes = std::fs::read(path).map_err(|e| format!("Couldn't read {name}: {e}"))?;
        Ok(LogoSource::Image { name, base64: base64::engine::general_purpose::STANDARD.encode(bytes) })
    }
}

pub fn motion(ui: &mut Ui, p: &mut Project, selected_key: &mut Option<(bool, usize, usize)>) {
    let t = &mut p.theme;
    section(ui, "Headline transitions", true, |ui| {
        grid(ui, "trans", |ui| {
            ui.label("Style");
            let mut style = t.motion.style;
            egui::ComboBox::from_id_salt("style").selected_text(style.label()).show_ui(ui, |ui| {
                for s in TransitionStyle::PRESETS {
                    ui.selectable_value(&mut style, s, s.label());
                }
                ui.selectable_value(&mut style, TransitionStyle::Custom, "Custom");
            });
            if style != t.motion.style {
                t.motion.apply_style(style);
                *selected_key = None;
            }
            ui.end_row();
            let lbl29 = ui.label("Playback").id;
            egui::ComboBox::from_id_salt("playback")
                .selected_text(t.motion.playback.label())
                .show_ui(ui, |ui| {
                    for pb in Playback::ALL {
                        ui.selectable_value(&mut t.motion.playback, pb, pb.label());
                    }
                })
                .response
                .labelled_by(lbl29);
            ui.end_row();
            let m = &mut t.motion;
            num(ui, "Hold time", &mut m.hold_seconds, 0.0..=600.0, 0.1, " s");
            num(ui, "Gap between items", &mut m.gap_seconds, 0.0..=60.0, 0.05, " s");
            num(ui, "Speaker switch every", &mut m.speaker_cycle_seconds, 0.2..=60.0, 0.05, " s");
            num(ui, "Speaker fade", &mut m.speaker_fade_seconds, 0.0..=5.0, 0.01, " s");
            num(ui, "Bug/crawl fade", &mut m.component_fade_seconds, 0.0..=5.0, 0.01, " s");
            num(ui, "Equalizer cycle", &mut m.eq_seconds, 0.1..=5.0, 0.01, " s");
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new("Transition keyframes. Times are seconds from the start of the enter or exit.")
                .weak()
                .small(),
        );
        for (is_enter, anim) in [(true, &mut t.motion.enter), (false, &mut t.motion.exit)] {
            let title = if is_enter { "Enter" } else { "Exit" };
            egui::CollapsingHeader::new(format!("{title} ({:.2} s)", anim.duration())).id_salt(title).show(ui, |ui| {
                for (ti, (label, track)) in anim.tracks_mut().into_iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(label).small());
                        if ui.small_button("+ key").clicked() {
                            let v = track.sample(track.end()).unwrap_or(0.0);
                            let i = track.insert(ntg_core::keyframe::Key::new(
                                track.end() + 0.1,
                                v,
                                ntg_core::Easing::Linear,
                            ));
                            *selected_key = Some((is_enter, ti, i));
                        }
                    });
                    let mut remove = None;
                    let n = track.len();
                    for ki in 0..n {
                        let sel = *selected_key == Some((is_enter, ti, ki));
                        let key = *track.keys().get(ki).unwrap();
                        ui.horizontal(|ui| {
                            if ui.selectable_label(sel, format!("{:.3} s", key.t)).clicked() {
                                *selected_key = Some((is_enter, ti, ki));
                            }
                            let mut v = key.v;
                            if ui.add(egui::DragValue::new(&mut v).speed(0.01).max_decimals(3)).changed()
                                && let Some(k) = track.get_mut(ki)
                            {
                                k.v = v;
                            }
                            ui.label(RichText::new(key.ease.label()).weak().small());
                            if ui.small_button("×").on_hover_text("Delete key").clicked() {
                                remove = Some(ki);
                            }
                        });
                    }
                    if let Some(ki) = remove {
                        track.remove(ki);
                        *selected_key = None;
                    }
                }
            });
        }
        if let Some((is_enter, ti, ki)) = *selected_key {
            let anim = if is_enter { &mut t.motion.enter } else { &mut t.motion.exit };
            let mut tracks = anim.tracks_mut();
            if let Some((label, track)) = tracks.get_mut(ti)
                && let Some(k) = track.get_mut(ki)
            {
                ui.separator();
                ui.label(RichText::new(format!("{} key at {:.3} s", label, k.t)).strong());
                let mut time = k.t as f32;
                let mut changed_time = false;
                ui.horizontal(|ui| {
                    ui.label("Time");
                    changed_time =
                        ui.add(egui::DragValue::new(&mut time).range(0.0..=60.0).speed(0.005).suffix(" s")).changed();
                });
                easing_editor(ui, &mut k.ease);
                if changed_time {
                    let ni = track.move_key(ki, time as f64);
                    *selected_key = Some((is_enter, ti, ni));
                }
            }
            if t.motion.style != TransitionStyle::Custom {
                // Any keyframe edit turns the style into Custom so presets don't overwrite it.
                let (e, x) = t.motion.style.tracks();
                if e != t.motion.enter || x != t.motion.exit {
                    t.motion.style = TransitionStyle::Custom;
                }
            }
        }
    });

    section(ui, "Bug timing", false, |ui| {
        grid(ui, "bugt", |ui| {
            let b = &mut t.bug;
            num(ui, "Info time", &mut b.info_seconds, 0.2..=120.0, 0.05, " s");
            num(ui, "Info roll", &mut b.info_roll_seconds, 0.0..=5.0, 0.01, " s");
            num(ui, "Pulse cycle", &mut b.pulse_seconds, 0.1..=20.0, 0.05, " s");
            num(ui, "Pulse dims to", &mut b.pulse_min_opacity, 0.0..=1.0, 0.01, "");
        });
        ui.label("Info roll easing");
        easing_editor(ui, &mut t.bug.info_ease);
    });

    section(ui, "Crawl motion", false, |ui| {
        grid(ui, "crawlm", |ui| {
            num(ui, "Speed", &mut t.crawl.speed, 0.0..=3000.0, 1.0, " px/s");
            ui.label("Direction");
            ui.horizontal(|ui| {
                ui.radio_value(&mut t.crawl.leftward, true, "Right to left");
                ui.radio_value(&mut t.crawl.leftward, false, "Left to right");
            });
            ui.end_row();
        });
    });
}
