//! Small reusable widgets: color fields, timecode fields, the easing editor.

use egui::{Color32, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};
use ntg_core::Rgba;
use ntg_core::easing::{Direction, Easing, Family};
use ntg_core::timecode::{self, FrameRate};

pub fn to_c32(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

pub fn from_c32(c: Color32) -> Rgba {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    Rgba::new(r, g, b, a)
}

/// Color swatch + hex field. Returns true when changed.
pub fn color_field(ui: &mut Ui, c: &mut Rgba) -> bool {
    color_field_named(ui, "Color", c)
}

/// Gives a widget an accessible name (for screen readers and UI tests).
pub fn named(resp: Response, ty: egui::Role, name: &str) -> Response {
    let enabled = resp.enabled();
    let name = name.to_string();
    resp.widget_info(move || egui::WidgetInfo::labeled(ty, enabled, &name));
    resp
}

/// Color swatch + hex field with an accessible name.
pub fn color_field_named(ui: &mut Ui, name: &str, c: &mut Rgba) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let mut c32 = to_c32(*c);
        let r = egui::color_picker::color_edit_button_srgba(ui, &mut c32, egui::color_picker::Alpha::OnlyBlend);
        let r = named(r, egui::Role::ColorWell, name);
        if r.changed() {
            *c = from_c32(c32);
            changed = true;
        }
        let id = ui.scope_id().with("hex");
        let mut text = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_else(|| c.to_hex());
        let resp = ui.add(egui::TextEdit::singleline(&mut text).desired_width(78.0).font(egui::TextStyle::Monospace));
        let resp = named(resp, egui::Role::TextInput, &format!("{name} hex"));
        if resp.has_focus() {
            if let Ok(v) = text.parse::<Rgba>()
                && v != *c
            {
                *c = v;
                changed = true;
            }
            ui.data_mut(|d| d.insert_temp(id, text));
        } else {
            ui.data_mut(|d| d.remove::<String>(id));
        }
    });
    changed
}

/// Optional color override: checkbox + color.
pub fn optional_color(ui: &mut Ui, label: &str, value: &mut Option<Rgba>, fallback: Rgba) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let mut on = value.is_some();
        if ui.checkbox(&mut on, label).changed() {
            *value = on.then_some(fallback);
            changed = true;
        }
        if let Some(c) = value.as_mut() {
            changed |= color_field(ui, c);
        }
    });
    changed
}

/// A time field that accepts any duration syntax and shows timecode.
/// `value` is in seconds. Returns true when committed.
pub fn timecode_field(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    value: &mut f64,
    rate: FrameRate,
    width: f32,
) -> Response {
    let salt_name = format!("Time {id_salt:?}");
    let id = ui.scope_id().with(("tc", id_salt));
    let shown = timecode::format_timecode(rate.seconds_to_frames(*value), rate);
    let mut text = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_else(|| shown.clone());
    let mut resp = ui.add(egui::TextEdit::singleline(&mut text).desired_width(width).font(egui::TextStyle::Monospace));
    resp = named(resp, egui::Role::TextInput, &salt_name);
    let err = timecode::parse_duration(&text, rate).err();
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text.clone()));
    } else {
        ui.data_mut(|d| d.remove::<String>(id));
    }
    let commit = resp.lost_focus() || (resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
    if commit {
        if let Ok(f) = timecode::parse_duration(&text, rate) {
            let secs = rate.frames_to_seconds(f);
            if (secs - *value).abs() > 1e-9 {
                *value = secs;
                resp.mark_changed();
            }
        }
        ui.data_mut(|d| d.remove::<String>(id));
    }
    if let Some(e) = err
        && resp.has_focus()
    {
        resp = resp.on_hover_text(e.to_string());
        ui.painter().rect_stroke(
            resp.rect,
            2.0,
            Stroke::new(1.0, Color32::from_rgb(220, 80, 60)),
            egui::StrokeKind::Outside,
        );
    }
    resp
}

/// Number row: label on the left, drag value on the right.
pub fn num(
    ui: &mut Ui,
    label: &str,
    v: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    speed: f64,
    suffix: &str,
) -> bool {
    let id = ui.label(label).id;
    let r = ui.add(egui::DragValue::new(v).range(range).speed(speed).suffix(suffix)).labelled_by(id).changed();
    ui.end_row();
    r
}

pub fn easing_presets() -> Vec<(&'static str, Easing)> {
    vec![
        ("Linear", Easing::Linear),
        ("Hold", Easing::Hold),
        ("Ease", Easing::EASE),
        ("Ease in", Easing::EASE_IN),
        ("Ease out", Easing::EASE_OUT),
        ("Ease in-out", Easing::EASE_IN_OUT),
        ("Wipe (design)", Easing::bezier(0.7, 0.0, 0.2, 1.0)),
        ("Pop (design)", Easing::bezier(0.2, 0.8, 0.2, 1.0)),
        ("Spring", Easing::Spring { stiffness: 170.0, damping: 18.0, mass: 1.0 }),
        ("Steps (4)", Easing::Steps { count: 4 }),
    ]
}

/// Easing picker with a curve preview; bezier handles are draggable.
pub fn easing_editor(ui: &mut Ui, e: &mut Easing) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        let id = ui.label("Easing").id;
        egui::ComboBox::from_id_salt("ease_kind")
            .selected_text(e.label())
            .width(170.0)
            .show_ui(ui, |ui| {
                for (name, p) in easing_presets() {
                    if ui.selectable_label(*e == p, name).clicked() {
                        *e = p;
                        changed = true;
                    }
                }
                ui.separator();
                for f in Family::ALL {
                    for (d, dn) in [(Direction::In, "in"), (Direction::Out, "out"), (Direction::InOut, "in-out")] {
                        let cand = Easing::named(f, d);
                        if ui.selectable_label(*e == cand, format!("{} {dn}", f.label())).clicked() {
                            *e = cand;
                            changed = true;
                        }
                    }
                }
            })
            .response
            .labelled_by(id);
    });
    match e {
        Easing::CubicBezier { x1, y1, x2, y2 } => {
            ui.horizontal(|ui| {
                for (l, v, r) in
                    [("x1", x1, 0.0..=1.0), ("y1", y1, -2.0..=3.0), ("x2", x2, 0.0..=1.0), ("y2", y2, -2.0..=3.0)]
                {
                    let id = ui.label(l).id;
                    changed |=
                        ui.add(egui::DragValue::new(v).range(r).speed(0.01).max_decimals(3)).labelled_by(id).changed();
                }
            });
        }
        Easing::Spring { stiffness, damping, mass } => {
            ui.horizontal(|ui| {
                let id = ui.label("Stiffness").id;
                changed |= ui.add(egui::DragValue::new(stiffness).range(1.0..=2000.0)).labelled_by(id).changed();
                let id = ui.label("Damping").id;
                changed |= ui.add(egui::DragValue::new(damping).range(0.0..=200.0)).labelled_by(id).changed();
                let id = ui.label("Mass").id;
                changed |= ui.add(egui::DragValue::new(mass).range(0.05..=20.0).speed(0.05)).labelled_by(id).changed();
            });
        }
        Easing::Steps { count } => {
            ui.horizontal(|ui| {
                let id = ui.label("Steps").id;
                changed |= ui.add(egui::DragValue::new(count).range(1..=120)).labelled_by(id).changed();
            });
        }
        _ => {}
    }
    changed |= curve_view(ui, e);
    changed
}

/// Plots the curve. For bezier curves the two handles can be dragged.
fn curve_view(ui: &mut Ui, e: &mut Easing) -> bool {
    let size = Vec2::new(ui.available_width().min(260.0), 150.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let inner = rect.shrink2(Vec2::new(14.0, 28.0));
    let p = ui.painter_at(rect);
    let vis = ui.visuals();
    p.rect_filled(rect, 4.0, vis.extreme_bg_color);
    let to = |x: f32, y: f32| Pos2::new(inner.left() + x * inner.width(), inner.bottom() - y * inner.height());
    p.line_segment([to(0.0, 0.0), to(1.0, 0.0)], Stroke::new(1.0, vis.weak_text_color()));
    p.line_segment([to(0.0, 1.0), to(1.0, 1.0)], Stroke::new(1.0, vis.weak_text_color()));
    let pts: Vec<Pos2> = (0..=96)
        .map(|i| {
            let t = i as f32 / 96.0;
            to(t, e.eval(t))
        })
        .collect();
    p.add(egui::Shape::line(pts, Stroke::new(2.0, vis.selection.stroke.color)));
    let mut changed = false;
    if let Easing::CubicBezier { x1, y1, x2, y2 } = e {
        for (k, (hx, hy), anchor) in [(0, (x1, y1), to(0.0, 0.0)), (1, (x2, y2), to(1.0, 1.0))] {
            let pos = to(*hx, *hy);
            let id = ui.scope_id().with(("handle", k));
            let r = ui.interact(Rect::from_center_size(pos, Vec2::splat(14.0)), id, Sense::drag());
            if r.dragged()
                && let Some(m) = r.interact_pointer_pos()
            {
                *hx = ((m.x - inner.left()) / inner.width()).clamp(0.0, 1.0);
                *hy = ((inner.bottom() - m.y) / inner.height()).clamp(-2.0, 3.0);
                changed = true;
            }
            p.line_segment([anchor, pos], Stroke::new(1.0, vis.text_color()));
            p.circle_filled(pos, if r.hovered() || r.dragged() { 6.0 } else { 4.5 }, vis.text_color());
        }
    }
    changed
}
