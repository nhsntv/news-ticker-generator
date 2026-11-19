//! Transport controls and the timeline: rundown segments and keyframe tracks.

use crate::widgets::{easing_editor, timecode_field};
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use ntg_core::Easing;
use ntg_core::keyframe::{Key, Track};
use ntg_core::model::*;
use ntg_core::timecode;

pub struct TimelineState {
    pub px_per_sec: f32,
    pub scroll: f32,
    pub selected_key: Option<(Prop, usize)>,
    pub playing: bool,
    pub looping: bool,
    pub in_out: Option<(f64, f64)>,
    drag_segment: Option<usize>,
}

impl Default for TimelineState {
    fn default() -> Self {
        Self {
            px_per_sec: 12.0,
            scroll: 0.0,
            selected_key: None,
            playing: false,
            looping: true,
            in_out: None,
            drag_segment: None,
        }
    }
}

const GUTTER: f32 = 132.0;
const RULER_H: f32 = 22.0;
const SEG_H: f32 = 30.0;
const ROW_H: f32 = 22.0;

pub fn seg_color(i: usize) -> Color32 {
    const C: [Color32; 6] = [
        Color32::from_rgb(56, 92, 160),
        Color32::from_rgb(140, 70, 70),
        Color32::from_rgb(60, 120, 90),
        Color32::from_rgb(130, 100, 50),
        Color32::from_rgb(100, 70, 140),
        Color32::from_rgb(60, 110, 130),
    ];
    C[i % C.len()]
}

/// Transport bar. Returns true if the project changed.
pub fn transport(ui: &mut Ui, p: &mut Project, st: &mut TimelineState, playhead: &mut f64, total: f64) -> bool {
    let rate = p.export.rate;
    let fd = rate.frames_to_seconds(1);
    let mut changed = false;
    ui.horizontal(|ui| {
        if ui.button("Start").on_hover_text("Go to start (Home)").clicked() {
            *playhead = 0.0;
        }
        if ui.button("-1 fr").on_hover_text("Previous frame (Left)").clicked() {
            *playhead = (*playhead - fd).max(0.0);
        }
        let play_label = if st.playing { "Pause" } else { "Play" };
        if ui.button(play_label).on_hover_text("Play / pause (Space)").clicked() {
            st.playing = !st.playing;
        }
        if ui.button("+1 fr").on_hover_text("Next frame (Right)").clicked() {
            *playhead += fd;
        }
        if ui.button("End").on_hover_text("Go to end (End)").clicked() {
            *playhead = total;
        }
        ui.toggle_value(&mut st.looping, "Loop");
        ui.separator();
        let mut t = *playhead;
        if crate::widgets::named(
            timecode_field(ui, "playhead", &mut t, rate, 104.0),
            egui::Role::TextInput,
            "Playhead timecode",
        )
        .changed()
        {
            *playhead = t;
        }
        ui.label(
            RichText::new(format!("/ {}  {}", timecode::format_timecode(rate.seconds_to_frames(total), rate), rate))
                .weak(),
        );
        ui.separator();
        if ui.button("Set in").on_hover_text("I").clicked() {
            let out = st.in_out.map(|r| r.1).unwrap_or(total);
            st.in_out = Some((*playhead, out.max(*playhead + fd)));
        }
        if ui.button("Set out").on_hover_text("O").clicked() {
            let a = st.in_out.map(|r| r.0).unwrap_or(0.0);
            st.in_out = Some((a.min(*playhead - fd).max(0.0), *playhead));
        }
        if st.in_out.is_some() && ui.button("Clear in/out").clicked() {
            st.in_out = None;
        }
        ui.separator();
        let id = ui.label("Zoom").id;
        ui.add(egui::Slider::new(&mut st.px_per_sec, 1.0..=400.0).logarithmic(true).show_value(false)).labelled_by(id);
        ui.separator();
        let add = egui::ComboBox::from_id_salt("add_track").selected_text("Add keyframe track").show_ui(ui, |ui| {
            for prop in Prop::ALL {
                let exists = p.tracks.iter().any(|t| t.prop == prop);
                if ui.add_enabled(!exists, egui::Button::selectable(false, prop.label())).clicked() {
                    p.tracks.push(PropertyTrack {
                        prop,
                        track: Track::new(vec![Key::new(*playhead, prop.default_value(), Easing::EASE_IN_OUT)]),
                    });
                    changed = true;
                }
            }
        });
        crate::widgets::named(add.response, egui::Role::ComboBox, "Add keyframe track");
    });
    changed
}

/// The timeline area. Returns (project changed, configuration to select).
pub fn timeline(
    ui: &mut Ui,
    p: &mut Project,
    st: &mut TimelineState,
    playhead: &mut f64,
    total: f64,
) -> (bool, Option<usize>) {
    let rate = p.export.rate;
    let mut changed = false;
    let mut select_cfg = None;
    let rows = p.tracks.len();
    let height = RULER_H + SEG_H + 6.0 + rows as f32 * ROW_H + 8.0;
    let width = ui.available_width();
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(width, height.max(ui.available_height().min(260.0))), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    let vis = ui.visuals().clone();
    painter.rect_filled(rect, 0.0, vis.extreme_bg_color);

    let x0 = rect.left() + GUTTER;
    let area_w = (rect.width() - GUTTER).max(10.0);
    // Zoom with ctrl/cmd + wheel; pan with the wheel.
    if resp.hovered() {
        let (scroll, zoom, mods) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers));
        if zoom != 1.0 {
            st.px_per_sec = (st.px_per_sec * zoom).clamp(0.5, 600.0);
        } else if scroll.x != 0.0 || (scroll.y != 0.0 && !mods.command) {
            st.scroll = (st.scroll - (scroll.x + scroll.y) / st.px_per_sec).max(0.0);
        }
    }
    let t_to_x = |t: f64| x0 + ((t as f32 - st.scroll) * st.px_per_sec);
    let x_to_t = |x: f32| (((x - x0) / st.px_per_sec) + st.scroll).max(0.0) as f64;
    let snap = |t: f64| rate.frames_to_seconds(rate.seconds_to_frames(t));

    // ---- ruler
    let ruler = Rect::from_min_size(Pos2::new(x0, rect.top()), Vec2::new(area_w, RULER_H));
    let step = nice_step(80.0 / st.px_per_sec);
    let first = (st.scroll / step).floor() * step;
    let mut t = first;
    while t_to_x(t as f64) < rect.right() {
        let x = t_to_x(t as f64);
        if x >= x0 {
            painter.line_segment(
                [Pos2::new(x, ruler.bottom() - 6.0), Pos2::new(x, ruler.bottom())],
                Stroke::new(1.0, vis.weak_text_color()),
            );
            let tc = timecode::format_timecode(rate.seconds_to_frames(t as f64), rate);
            painter.text(
                Pos2::new(x + 3.0, ruler.top() + 2.0),
                Align2::LEFT_TOP,
                tc,
                FontId::monospace(10.0),
                vis.weak_text_color(),
            );
        }
        t += step;
    }
    if let Some((a, b)) = st.in_out {
        let r = Rect::from_x_y_ranges(t_to_x(a).max(x0)..=t_to_x(b).max(x0), ruler.y_range());
        painter.rect_filled(r, 0.0, vis.selection.bg_fill.gamma_multiply(0.35));
    }
    // End marker
    let ex = t_to_x(total);
    if ex > x0 {
        painter.line_segment(
            [Pos2::new(ex, rect.top()), Pos2::new(ex, rect.bottom())],
            Stroke::new(1.0, Color32::from_rgb(200, 90, 70)),
        );
    }

    // ---- segments
    let seg_top = ruler.bottom() + 2.0;
    painter.text(
        Pos2::new(rect.left() + 8.0, seg_top + SEG_H / 2.0),
        Align2::LEFT_CENTER,
        "Rundown",
        FontId::proportional(12.0),
        vis.text_color(),
    );
    let mut acc = 0.0;
    let pointer = ui.input(|i| i.pointer.interact_pos());
    let mut hover_edge = None;
    for (i, s) in p.rundown.segments.iter().enumerate() {
        let a = t_to_x(acc);
        let b = t_to_x(acc + s.duration);
        let r = Rect::from_x_y_ranges(a.max(x0)..=b.max(x0), seg_top..=seg_top + SEG_H);
        if r.width() > 0.5 {
            painter.rect_filled(r.shrink2(Vec2::new(0.5, 0.0)), 3.0, seg_color(i));
            let name = p.config(&s.config).map(|c| c.name.as_str()).unwrap_or("?");
            painter.with_clip_rect(r).text(
                r.left_center() + Vec2::new(6.0, 0.0),
                Align2::LEFT_CENTER,
                name,
                FontId::proportional(12.0),
                Color32::WHITE,
            );
        }
        if let Some(pp) = pointer
            && (pp.x - b).abs() < 5.0
            && (seg_top..=seg_top + SEG_H).contains(&pp.y)
        {
            hover_edge = Some(i);
        }
        acc += s.duration;
    }
    if hover_edge.is_some() || st.drag_segment.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }

    // ---- keyframe tracks
    let tracks_top = seg_top + SEG_H + 6.0;
    let mut remove_track = None;
    for (ri, pt) in p.tracks.iter_mut().enumerate() {
        let y = tracks_top + ri as f32 * ROW_H;
        let row = Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::new(rect.width(), ROW_H));
        if ri % 2 == 0 {
            painter.rect_filled(row, 0.0, vis.faint_bg_color);
        }
        painter.text(
            Pos2::new(rect.left() + 8.0, y + ROW_H / 2.0),
            Align2::LEFT_CENTER,
            pt.prop.label(),
            FontId::proportional(12.0),
            vis.text_color(),
        );
        // Remove button
        let xr = Rect::from_center_size(Pos2::new(rect.left() + GUTTER - 12.0, y + ROW_H / 2.0), Vec2::splat(14.0));
        let xresp = ui.interact(xr, ui.scope_id().with(("rm_track", ri)), Sense::click()).on_hover_text("Remove track");
        painter.text(
            xr.center(),
            Align2::CENTER_CENTER,
            "×",
            FontId::proportional(13.0),
            if xresp.hovered() { vis.strong_text_color() } else { vis.weak_text_color() },
        );
        if xresp.clicked() {
            remove_track = Some(ri);
        }
        // Curve preview between keys
        let keys = pt.track.keys().to_vec();
        for (ki, k) in keys.iter().enumerate() {
            let x = t_to_x(k.t);
            if x < x0 - 6.0 || x > rect.right() + 6.0 {
                continue;
            }
            let c = Pos2::new(x, y + ROW_H / 2.0);
            let id = ui.scope_id().with(("key", pt.prop as u8, ki));
            let kr = ui.interact(Rect::from_center_size(c, Vec2::splat(12.0)), id, Sense::click_and_drag());
            let selected = st.selected_key == Some((pt.prop, ki));
            if kr.clicked() || kr.drag_started() {
                st.selected_key = Some((pt.prop, ki));
            }
            if kr.dragged()
                && let Some(pp) = kr.interact_pointer_pos()
            {
                let ni = pt.track.move_key(ki, snap(x_to_t(pp.x)));
                st.selected_key = Some((pt.prop, ni));
                changed = true;
            }
            let col = if selected { vis.selection.stroke.color } else { vis.text_color() };
            let d = 5.0;
            painter.add(egui::Shape::convex_polygon(
                vec![c + Vec2::new(0.0, -d), c + Vec2::new(d, 0.0), c + Vec2::new(0.0, d), c + Vec2::new(-d, 0.0)],
                col,
                Stroke::NONE,
            ));
        }
        // Double-click on a row adds a key at that time.
        let row_area = Rect::from_x_y_ranges(x0..=rect.right(), row.y_range());
        let rr = ui.interact(row_area, ui.scope_id().with(("row", ri)), Sense::click());
        if rr.double_clicked()
            && let Some(pp) = rr.interact_pointer_pos()
        {
            let t = snap(x_to_t(pp.x));
            let v = pt.track.sample(t).unwrap_or(pt.prop.default_value());
            let i = pt.track.insert(Key::new(t, v, Easing::EASE_IN_OUT));
            st.selected_key = Some((pt.prop, i));
            changed = true;
        }
    }
    if let Some(ri) = remove_track {
        p.tracks.remove(ri);
        st.selected_key = None;
        changed = true;
    }

    // ---- segment edge dragging and playhead scrubbing
    if resp.drag_started() {
        st.drag_segment = hover_edge;
    }
    if (resp.dragged() || resp.clicked())
        && let Some(pp) = resp.interact_pointer_pos()
    {
        if let Some(i) = st.drag_segment {
            let start: f64 = p.rundown.segments[..i].iter().map(|s| s.duration).sum();
            let d = snap((x_to_t(pp.x) - start).max(0.0));
            if (p.rundown.segments[i].duration - d).abs() > 1e-9 {
                p.rundown.segments[i].duration = d;
                changed = true;
            }
        } else if pp.y < seg_top || resp.dragged() {
            *playhead = snap(x_to_t(pp.x));
        } else if (seg_top..=seg_top + SEG_H).contains(&pp.y) {
            let t = x_to_t(pp.x);
            let mut acc = 0.0;
            for s in &p.rundown.segments {
                if t >= acc && t < acc + s.duration {
                    select_cfg = p.config_index(&s.config);
                    break;
                }
                acc += s.duration;
            }
            *playhead = snap(t);
        }
    }
    if resp.drag_stopped() {
        st.drag_segment = None;
    }

    // ---- playhead
    let px = t_to_x(*playhead);
    if px >= x0 {
        painter.line_segment(
            [Pos2::new(px, rect.top()), Pos2::new(px, rect.bottom())],
            Stroke::new(1.5, Color32::from_rgb(240, 200, 60)),
        );
    }
    // Keep the playhead visible while playing.
    if st.playing && (px > rect.right() - 20.0 || px < x0) {
        st.scroll = (*playhead as f32 - 1.0).max(0.0);
    }
    (changed, select_cfg)
}

fn nice_step(min: f32) -> f32 {
    for s in [1.0 / 30.0, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 1800.0, 3600.0] {
        if s >= min {
            return s;
        }
    }
    7200.0
}

/// Editor for the selected project keyframe (value, time, easing).
pub fn key_editor(ui: &mut Ui, p: &mut Project, st: &mut TimelineState) -> bool {
    let Some((prop, ki)) = st.selected_key else {
        ui.label(
            RichText::new("Select a keyframe to edit its value and easing. Double-click a track to add one.").weak(),
        );
        return false;
    };
    let rate = p.export.rate;
    let Some(pt) = p.tracks.iter_mut().find(|t| t.prop == prop) else {
        st.selected_key = None;
        return false;
    };
    let Some(k) = pt.track.get_mut(ki) else {
        st.selected_key = None;
        return false;
    };
    let mut changed = false;
    ui.label(RichText::new(prop.label()).strong());
    let mut t = k.t;
    let mut del = false;
    ui.horizontal(|ui| {
        ui.label("Time");
        let r = timecode_field(ui, ("keyt", prop as u8, ki), &mut t, rate, 100.0);
        let id = ui.label("Value").id;
        changed |= ui.add(egui::DragValue::new(&mut k.v).speed(0.5)).labelled_by(id).changed();
        del = ui.button("Delete key").clicked();
        if r.changed() {
            changed = true;
        }
    });
    ui.label("Easing to the next key");
    changed |= easing_editor(ui, &mut k.ease);
    if (t - k.t).abs() > 1e-9 {
        let ni = pt.track.move_key(ki, t);
        st.selected_key = Some((prop, ni));
        changed = true;
    }
    if del {
        pt.track.remove(ki);
        st.selected_key = None;
        changed = true;
    }
    changed
}
