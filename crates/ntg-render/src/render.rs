//! Frame composition: lays out the header, bug and crawl for a [`Scene`] and
//! draws them.
//!
//! Layout happens in *content units*: reference pixels (1920×1080 canvas)
//! multiplied by the theme's UI scale. Each component is drawn into its own
//! small layer so opacity, clipping and wipes behave like CSS groups.

use crate::logo::LogoCache;
use crate::text::{Shaped, TextEngine, apply_case};
use ntg_core::Rgba;
use ntg_core::model::*;
use ntg_core::parse;
use ntg_core::timing::{self, Scene};
use ntg_fonts::FontLibrary;
use resvg::tiny_skia::{
    self as sk, FillRule, FilterQuality, Paint, PathBuilder, Pattern, Pixmap, PixmapPaint, Rect, SpreadMode, Transform,
};

#[derive(Clone, Debug, PartialEq)]
pub struct FrameOptions {
    pub width: u32,
    pub height: u32,
    /// Draw the preview background and camera label (editor only).
    pub preview: bool,
    /// Solid fill behind the graphics (used when exporting without alpha).
    pub background: Option<Rgba>,
}

impl FrameOptions {
    pub fn export(width: u32, height: u32, background: Option<Rgba>) -> Self {
        Self { width, height, preview: false, background }
    }
}

pub struct Renderer {
    pub text: TextEngine,
    logo: LogoCache,
}

/// Content-space rectangle.
#[derive(Clone, Copy, Debug, PartialEq)]
struct R {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl R {
    fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w: w.max(0.0), h: h.max(0.0) }
    }
    fn right(&self) -> f32 {
        self.x + self.w
    }
    fn bottom(&self) -> f32 {
        self.y + self.h
    }
    fn intersect(&self, o: &R) -> R {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        R::new(x, y, self.right().min(o.right()) - x, self.bottom().min(o.bottom()) - y)
    }
    fn sk(&self) -> Option<Rect> {
        Rect::from_xywh(self.x, self.y, self.w, self.h)
    }
}

/// An offscreen group. `tf` maps content units to this layer's pixels.
struct Layer {
    pm: Pixmap,
    x0: i32,
    y0: i32,
    tf: Transform,
}

impl Layer {
    /// Creates a layer covering `rect` (content units) as mapped by `parent_tf`
    /// into a parent of size `bounds`. Returns None when nothing is visible.
    fn new(parent_tf: Transform, rect: R, bounds: (u32, u32)) -> Option<Layer> {
        let r = rect.sk()?;
        let m = r.transform(parent_tf)?;
        let x0 = m.left().floor().max(0.0);
        let y0 = m.top().floor().max(0.0);
        let x1 = m.right().ceil().min(bounds.0 as f32);
        let y1 = m.bottom().ceil().min(bounds.1 as f32);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let pm = Pixmap::new((x1 - x0) as u32, (y1 - y0) as u32)?;
        Some(Layer { pm, x0: x0 as i32, y0: y0 as i32, tf: parent_tf.post_translate(-x0, -y0) })
    }

    fn size(&self) -> (u32, u32) {
        (self.pm.width(), self.pm.height())
    }

    /// Composites onto `dst`, optionally clipped to `clip` (in dst pixels).
    fn composite(self, dst: &mut Pixmap, opacity: f32, clip: Option<Rect>) {
        let opacity = if opacity.is_finite() { opacity.clamp(0.0, 1.0) } else { 0.0 };
        if opacity <= 0.0 {
            return;
        }
        match clip {
            None => {
                let paint = PixmapPaint { opacity, ..Default::default() };
                dst.draw_pixmap(self.x0, self.y0, self.pm.as_ref(), &paint, Transform::identity(), None);
            }
            Some(c) => {
                let mine =
                    Rect::from_xywh(self.x0 as f32, self.y0 as f32, self.pm.width() as f32, self.pm.height() as f32);
                let Some(r) = mine.and_then(|m| m.intersect(&c)) else { return };
                let shader = Pattern::new(
                    self.pm.as_ref(),
                    SpreadMode::Pad,
                    FilterQuality::Nearest,
                    opacity,
                    Transform::from_translate(self.x0 as f32, self.y0 as f32),
                );
                let paint = Paint { shader, anti_alias: true, ..Default::default() };
                dst.fill_rect(r, &paint, Transform::identity(), None);
            }
        }
    }
}

fn paint(c: Rgba) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c.r, c.g, c.b, c.a);
    p.anti_alias = true;
    p
}

fn fill(pm: &mut Pixmap, tf: Transform, r: R, c: Rgba) {
    if c.a == 0 {
        return;
    }
    if let Some(rect) = r.sk() {
        pm.fill_rect(rect, &paint(c), tf, None);
    }
}

/// Rounded rectangle with per-corner radii (tl, tr, br, bl).
fn fill_round(pm: &mut Pixmap, tf: Transform, r: R, radii: [f32; 4], c: Rgba) {
    if c.a == 0 || r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    if radii.iter().all(|&x| x <= 0.0) {
        return fill(pm, tf, r, c);
    }
    if let Some(path) = round_rect_path(r, radii) {
        pm.fill_path(&path, &paint(c), FillRule::Winding, tf, None);
    }
}

fn round_rect_path(r: R, radii: [f32; 4]) -> Option<sk::Path> {
    let max = (r.w.min(r.h)) / 2.0;
    let [tl, tr, br, bl] = radii.map(|x| x.clamp(0.0, max));
    let k = 0.552_284_8; // circle approximation
    let mut pb = PathBuilder::new();
    pb.move_to(r.x + tl, r.y);
    pb.line_to(r.right() - tr, r.y);
    pb.cubic_to(r.right() - tr + tr * k, r.y, r.right(), r.y + tr - tr * k, r.right(), r.y + tr);
    pb.line_to(r.right(), r.bottom() - br);
    pb.cubic_to(r.right(), r.bottom() - br + br * k, r.right() - br + br * k, r.bottom(), r.right() - br, r.bottom());
    pb.line_to(r.x + bl, r.bottom());
    pb.cubic_to(r.x + bl - bl * k, r.bottom(), r.x, r.bottom() - bl + bl * k, r.x, r.bottom() - bl);
    pb.line_to(r.x, r.y + tl);
    pb.cubic_to(r.x, r.y + tl - tl * k, r.x + tl - tl * k, r.y, r.x + tl, r.y);
    pb.close();
    pb.finish()
}

/// Clears everything outside a rounded rectangle (content units) in a layer.
fn round_mask(layer: &mut Layer, r: R, radii: [f32; 4]) {
    if radii.iter().all(|&x| x <= 0.0) {
        return;
    }
    let (w, h) = layer.size();
    let Some(mut mask) = sk::Mask::new(w, h) else { return };
    if let Some(path) = round_rect_path(r, radii) {
        mask.fill_path(&path, FillRule::Winding, true, layer.tf);
        layer.pm.apply_mask(&mask);
    }
}

// ------------------------------------------------------------------ layouts

#[derive(Clone, Debug)]
enum Sub {
    Text(String),
    Byline { name: String, role: String },
}

#[derive(Clone, Debug)]
enum PanelContent {
    Headline { lines: Vec<String>, size: f32, sub: Option<Sub> },
    Speakers { speakers: Vec<(String, String, f32)>, location: Option<(String, Vec<String>)> },
}

#[derive(Clone, Debug)]
struct HeaderLayout {
    tab: Option<(String, f32)>,
    panel: Option<(f32, PanelContent)>,
}

impl HeaderLayout {
    fn height(&self, th: &Theme) -> f32 {
        let tab = if self.tab.is_some() { th.header.tab_height } else { 0.0 };
        tab + self.panel.as_ref().map(|p| p.0).unwrap_or(0.0)
    }
}

struct Geometry {
    /// Output pixels per content unit.
    k: f32,
    /// Content-space width of the graphics area.
    cont_w: f32,
    /// Pixel position of content origin (top-left of the graphics block).
    origin: (f32, f32),
    base: f32,
}

impl Renderer {
    pub fn new(fonts: FontLibrary) -> Self {
        Self { text: TextEngine::new(fonts), logo: LogoCache::default() }
    }

    pub fn fonts(&self) -> &FontLibrary {
        &self.text.fonts
    }

    pub fn fonts_mut(&mut self) -> &mut FontLibrary {
        &mut self.text.fonts
    }

    /// Renders the project at time `t`.
    pub fn render(&mut self, p: &Project, t: f64, opts: &FrameOptions) -> Pixmap {
        let scene = timing::evaluate(p, t);
        self.render_scene(p, &scene, opts)
    }

    pub fn render_scene(&mut self, p: &Project, scene: &Scene, opts: &FrameOptions) -> Pixmap {
        let w = opts.width.clamp(1, MAX_DIMENSION);
        let h = opts.height.clamp(1, MAX_DIMENSION);
        let mut pm = Pixmap::new(w, h).expect("non-zero size");
        self.render_into(p, scene, opts, &mut pm);
        pm
    }

    /// Draws into an existing pixmap (cleared first). The pixmap size wins
    /// over `opts.width/height`.
    pub fn render_into(&mut self, p: &Project, scene: &Scene, opts: &FrameOptions, pm: &mut Pixmap) {
        let th = &p.theme;
        if opts.preview {
            let c = th.palette.preview_bg;
            pm.fill(sk::Color::from_rgba8(c.r, c.g, c.b, 255));
        } else if let Some(c) = opts.background {
            pm.fill(sk::Color::from_rgba8(c.r, c.g, c.b, c.a));
        } else {
            pm.fill(sk::Color::TRANSPARENT);
        }
        let (w, h) = (pm.width() as f32, pm.height() as f32);
        let base = (w / REF_WIDTH).min(h / REF_HEIGHT);
        if opts.preview {
            self.draw_preview_label(p, scene, pm, base);
        }
        let master = scene.master_opacity.clamp(0.0, 1.0);
        if master <= 0.0 {
            return;
        }
        let scale = (th.layout.scale * scene.master_scale).clamp(0.01, 100.0);
        let ref_w = w / base;
        let ref_h = h / base;
        let cont_w = ((ref_w - 2.0 * th.layout.margin_x) / scale).max(1.0);

        // ---- measure rows
        let bug_present = !scene.bugs.is_empty();
        let bug_w = th.bug.width;
        let header_w = (cont_w - if bug_present { bug_w + th.layout.column_gap } else { 0.0 }).max(1.0);
        let header_layouts: Vec<HeaderLayout> =
            scene.headers.iter().map(|hs| self.layout_header(p, hs.config, hs.item, header_w)).collect();
        let header_h = header_layouts.iter().map(|l| l.height(th)).fold(0.0, f32::max);
        let bug_h = scene.bugs.iter().map(|b| self.bug_height(th, &p.configs[b.config])).fold(0.0, f32::max);
        let row1_h = header_h.max(bug_h);
        let crawl_present = !scene.crawls.is_empty();
        let crawl_h = (th.crawl.text.size * th.crawl.height_ratio).round();
        let edge = if th.layout.edges { th.layout.edge_px } else { 0.0 };
        let total_h = row1_h + if crawl_present { th.layout.row_gap + crawl_h + edge } else { 0.0 };
        let top_ref = ref_h - th.layout.margin_bottom - total_h * scale;
        let g = Geometry { k: base * scale, cont_w, origin: (base * th.layout.margin_x, base * top_ref), base };
        let tf_for = |dx: f32, dy: f32| {
            Transform::from_row(g.k, 0.0, 0.0, g.k, g.origin.0 + dx * g.base, g.origin.1 + dy * g.base)
        };

        // ---- crawl (back), bug, then headers on top
        if crawl_present {
            let tf = tf_for(scene.crawl_offset.0, scene.crawl_offset.1);
            for cs in &scene.crawls {
                let op = cs.opacity * scene.crawl_opacity * master;
                self.draw_crawl(
                    p,
                    &p.configs[cs.config],
                    cs.distance,
                    R::new(0.0, row1_h + th.layout.row_gap, g.cont_w, crawl_h),
                    edge,
                    tf,
                    op,
                    pm,
                );
            }
        }
        if bug_present {
            let tf = tf_for(scene.bug_offset.0, scene.bug_offset.1);
            for b in &scene.bugs {
                let cfg = &p.configs[b.config];
                let bh = self.bug_height(th, cfg);
                let r = R::new(g.cont_w - bug_w, row1_h - bh, bug_w, bh);
                let op = b.opacity * scene.bug_opacity * master;
                self.draw_bug(p, cfg, b, r, tf, op, g.k, pm);
            }
        }
        let tf = tf_for(scene.header_offset.0, scene.header_offset.1);
        for (hs, hl) in scene.headers.iter().zip(&header_layouts) {
            let cfg = &p.configs[hs.config];
            let op = scene.header_opacity * master;
            self.draw_header(p, cfg, hs, hl, header_w, row1_h, tf, op, scene.eq, pm);
        }
    }

    fn draw_preview_label(&mut self, p: &Project, scene: &Scene, pm: &mut Pixmap, base: f32) {
        let Some(ci) = scene.on_air else { return };
        let label = &p.configs[ci].preview_label;
        if label.trim().is_empty() {
            return;
        }
        let style = TextStyle::new(FontSpec::new("Roboto Condensed", 700), 22.0, 0.3);
        let shaped = self.text.shape(label, &style.font, style.size, style.tracking);
        let (w, h) = (pm.width() as f32 / base, pm.height() as f32 / base);
        let tf = Transform::from_scale(base, base);
        let x = (w - shaped.width) / 2.0;
        let y = h / 2.0 + (shaped.ascent - shaped.descent) / 2.0;
        let mut pmm = pm.as_mut();
        self.text.draw(&mut pmm, &shaped, x, y, Rgba::rgb(0x4a, 0x51, 0x60), tf);
    }

    // -------------------------------------------------------------- text helpers

    fn shape_style(&mut self, text: &str, style: &TextStyle, size: f32, upper: bool) -> Shaped {
        let t = apply_case(text, upper);
        self.text.shape(&t, &style.font, size, style.tracking)
    }

    /// Draws one line vertically centered in a line box of height `line_h`
    /// whose top is at `top`. Returns the width drawn.
    #[allow(clippy::too_many_arguments)]
    fn line(
        &mut self,
        pm: &mut Pixmap,
        tf: Transform,
        shaped: &Shaped,
        x: f32,
        top: f32,
        line_h: f32,
        color: Rgba,
    ) -> f32 {
        let baseline = top + (line_h - (shaped.ascent + shaped.descent)) / 2.0 + shaped.ascent;
        let mut pmm = pm.as_mut();
        self.text.draw(&mut pmm, shaped, x, baseline, color, tf);
        shaped.width
    }

    fn fitted(&mut self, text: &str, style: &TextStyle, size: f32, upper: bool, max_w: f32) -> Shaped {
        let t = apply_case(text, upper);
        let fit = self.text.ellipsize(&t, style, size, max_w.max(0.0));
        self.text.shape(&fit, &style.font, size, style.tracking)
    }

    // -------------------------------------------------------------- header

    fn layout_header(&mut self, p: &Project, ci: usize, item: usize, header_w: f32) -> HeaderLayout {
        let th = &p.theme;
        let hs = &th.header;
        let cfg = &p.configs[ci];
        let upper = th.layout.uppercase;
        let tab_space = hs.tab_max_width.min(header_w);
        let tab_layout = |me: &mut Self, text: &str| -> Option<(String, f32)> {
            if text.trim().is_empty() {
                return None;
            }
            let t = apply_case(text, upper);
            let fit = me.text.ellipsize(&t, &hs.tab, hs.tab.size, tab_space - 2.0 * hs.tab_pad_x);
            let w = me.text.measure(&fit, &hs.tab, hs.tab.size) + 2.0 * hs.tab_pad_x;
            Some((fit, w.min(tab_space)))
        };
        match cfg.mode {
            HeaderMode::None => HeaderLayout { tab: None, panel: None },
            HeaderMode::Chip => {
                let lines = parse::lines(&cfg.queue);
                let text = lines.get(item % lines.len().max(1)).map(|l| {
                    let parts: Vec<&str> = l.split('|').map(str::trim).collect();
                    if parts[0].is_empty() { cfg.tab.clone() } else { parts[0].to_string() }
                });
                let text = text.unwrap_or_else(|| cfg.tab.clone());
                HeaderLayout { tab: tab_layout(self, &text), panel: None }
            }
            HeaderMode::Headline => {
                let q = parse::queue(&cfg.queue, &cfg.tab, cfg.sub_style);
                let it = if q.is_empty() {
                    parse::HeadlineItem { tab: cfg.tab.clone(), head: String::new(), sub: String::new(), byline: None }
                } else {
                    q[item % q.len()].clone()
                };
                let has_sub = !it.sub.is_empty();
                let text_avail = (header_w - 2.0 * hs.panel_pad_x - 12.0).max(10.0);
                let m = hs.headline.size;
                let k = if has_sub { 2.0 / 3.0 } else { 1.0 };
                let red = if has_sub { hs.with_sub_reduction } else { 0.0 };
                let head = apply_case(&it.head, upper);
                let mut chosen: Option<(Vec<String>, f32)> = None;
                for s in &hs.fit_steps_one {
                    let size = (m - red - s * k).max(hs.headline_min);
                    if self.text.measure(&head, &hs.headline, size) <= text_avail {
                        chosen = Some((vec![head.clone()], size));
                        break;
                    }
                }
                if chosen.is_none() {
                    let steps = if hs.fit_steps_two.is_empty() { vec![0.0] } else { hs.fit_steps_two.clone() };
                    for (i, s) in steps.iter().enumerate() {
                        let size = (m - red - s * k).max(hs.headline_min);
                        let lines = self.text.wrap(&head, &hs.headline, size, text_avail, 2);
                        let fits = lines.last().is_none_or(|l| !l.ends_with('…'));
                        if fits || i + 1 == steps.len() {
                            chosen = Some((lines, size));
                            break;
                        }
                    }
                }
                let (lines, size) = chosen.unwrap_or((vec![head], m));
                let sub = if !has_sub {
                    None
                } else if let Some((n, r)) = it.byline.clone() {
                    Some(Sub::Byline { name: n, role: r })
                } else {
                    Some(Sub::Text(it.sub.clone()))
                };
                let content_h =
                    lines.len().max(1) as f32 * size * hs.headline.line_height + if sub.is_some() { 33.0 } else { 0.0 };
                let panel_h = hs.panel_min_height.max((content_h + 36.0).round());
                HeaderLayout {
                    tab: tab_layout(self, &it.tab),
                    panel: Some((panel_h, PanelContent::Headline { lines, size, sub })),
                }
            }
            HeaderMode::Speakers => {
                let mut sp = parse::speakers(&cfg.speakers, 4);
                if sp.is_empty() {
                    sp.push(parse::Speaker { name: "Name".into(), role: "Role".into() });
                }
                let loc = !cfg.location.trim().is_empty();
                let n = sp.len() as f32;
                let cell_w = (header_w - if loc { hs.location_width } else { 0.0 }) / n;
                let name_avail = cell_w - 2.0 * hs.speaker_pad_x - 70.0;
                let big = hs.speaker_name.size.min(hs.headline.size);
                let speakers = sp
                    .into_iter()
                    .map(|s| {
                        let name = apply_case(&s.name, upper);
                        let size = if self.text.measure(&name, &hs.speaker_name, big) <= name_avail {
                            big
                        } else {
                            (big - 12.0).max(hs.headline_min)
                        };
                        (s.name, s.role, size)
                    })
                    .collect();
                let location = loc.then(|| {
                    let w = hs.location_width - 2.0 * 27.0;
                    let lines = self.text.wrap(&apply_case(&cfg.location, upper), &hs.location, hs.location.size, w, 2);
                    (cfg.location_label.clone(), lines)
                });
                HeaderLayout {
                    tab: tab_layout(self, &cfg.tab),
                    panel: Some((hs.panel_min_height, PanelContent::Speakers { speakers, location })),
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_header(
        &mut self,
        p: &Project,
        cfg: &Configuration,
        hs: &timing::HeaderState,
        hl: &HeaderLayout,
        header_w: f32,
        row1_h: f32,
        tf: Transform,
        opacity: f32,
        eq: [f32; 3],
        pm: &mut Pixmap,
    ) {
        if opacity <= 0.0 {
            return;
        }
        let th = &p.theme;
        let st = &th.header;
        let c = th.colors(cfg.tone);
        let rad = th.layout.radius;
        let pose = hs.pose;
        let bounds = (pm.width(), pm.height());
        let panel_h = hl.panel.as_ref().map(|x| x.0).unwrap_or(0.0);
        let panel_top = row1_h - panel_h;
        let tab_top = panel_top - st.tab_height;

        // ---- tab: a window of fixed size; the tab box slides down out of it.
        if let Some((text, tab_w)) = &hl.tab {
            let window = R::new(0.0, tab_top, *tab_w, st.tab_height);
            if let Some(mut layer) = Layer::new(tf, window, bounds) {
                let dy = pose.tab_dy * st.tab_height;
                let bx = R::new(0.0, tab_top + dy, *tab_w, st.tab_height);
                let radii = [rad, rad, 0.0, 0.0];
                fill_round(&mut layer.pm, layer.tf, bx, radii, c.tab_bg);
                if th.layout.edges {
                    fill(&mut layer.pm, layer.tf, R::new(bx.x, bx.y, bx.w, th.layout.tab_edge_px), c.tab_edge);
                }
                let shaped = self.text.shape(text, &st.tab.font, st.tab.size, st.tab.tracking);
                self.line(&mut layer.pm, layer.tf, &shaped, st.tab_pad_x, bx.y, st.tab_height, c.tab_fg);
                round_mask(&mut layer, bx, radii);
                let clip = window.sk().and_then(|r| r.transform(tf));
                layer.composite(pm, opacity, clip);
            }
        }

        let Some((panel_h, content)) = &hl.panel else { return };
        let panel = R::new(0.0, panel_top, header_w, *panel_h);
        let panel_radii = [0.0, rad, rad, rad];

        // ---- the "white" group: background, edge and content.
        let vis_w = (1.0 - pose.panel_clip).clamp(0.0, 1.0) * header_w;
        let shift = pose.panel_x * header_w;
        let group = R::new(shift, panel_top, header_w, *panel_h);
        let visible = R::new(shift, panel_top, vis_w, *panel_h).intersect(&panel);
        if visible.w > 0.0
            && pose.panel_opacity > 0.0
            && let Some(mut layer) = Layer::new(tf, group, bounds)
        {
            let ltf = layer.tf;
            fill(&mut layer.pm, ltf, group, c.panel_bg);
            let edge = if th.layout.edges { th.layout.edge_px } else { 0.0 };
            let text_op = pose.text_opacity.clamp(0.0, 1.0);
            let dy = pose.text_dy;
            match content {
                PanelContent::Headline { lines, size, sub } => {
                    let fg = c.panel_fg.with_alpha_mul(text_op);
                    let lh = size * st.headline.line_height;
                    let block_h = lines.len() as f32 * lh + if sub.is_some() { 3.0 + 30.0 } else { 0.0 };
                    let area_h = panel_h - edge;
                    let mut y = panel_top + (area_h - block_h) / 2.0 + dy;
                    let x = shift + st.panel_pad_x;
                    let max_w = header_w - 2.0 * st.panel_pad_x;
                    for l in lines {
                        let shaped = self.text.shape(l, &st.headline.font, *size, st.headline.tracking);
                        self.line(&mut layer.pm, ltf, &shaped, x, y, lh, fg);
                        y += lh;
                    }
                    match sub {
                        Some(Sub::Text(s)) => {
                            let shaped = self.fitted(s, &st.sub, st.sub.size, false, max_w);
                            self.line(&mut layer.pm, ltf, &shaped, x, y + 3.0, 30.0, fg);
                        }
                        Some(Sub::Byline { name, role }) => {
                            self.draw_byline(p, &mut layer, x, y + 3.0, max_w, name, role, &c, fg, text_op);
                        }
                        None => {}
                    }
                }
                PanelContent::Speakers { speakers, location } => {
                    // Speakers fade/slide as one group (backgrounds included).
                    let area = R::new(shift, panel_top + dy, header_w, panel_h - edge);
                    if let Some(mut sl) = Layer::new(ltf, area, layer.size()) {
                        self.draw_speakers(p, &mut sl, area, speakers, location.as_ref(), &hs.speaker_active, &c, eq);
                        sl.composite(&mut layer.pm, text_op, None);
                    }
                }
            }
            if edge > 0.0 {
                fill(&mut layer.pm, ltf, R::new(group.x, group.bottom() - edge, group.w, edge), c.panel_edge);
            }
            round_mask(&mut layer, group, panel_radii);
            let clip = visible.sk().and_then(|r| r.transform(tf));
            layer.composite(pm, opacity * pose.panel_opacity, clip);
        }

        // ---- wipe bar
        let wl = pose.wipe_left.clamp(0.0, 1.0) * header_w;
        let wr = pose.wipe_right.clamp(0.0, 1.0) * header_w;
        let bar = R::new(wl, panel_top, header_w - wl - wr, *panel_h);
        if bar.w > 0.01
            && let Some(mut layer) = Layer::new(tf, bar, bounds)
        {
            let ltf = layer.tf;
            fill(&mut layer.pm, ltf, bar, c.wipe);
            let strip = 8.0f32.min(bar.w);
            fill(&mut layer.pm, ltf, R::new(bar.right() - strip, bar.y, strip, bar.h), c.wipe_edge);
            round_mask(&mut layer, panel, panel_radii);
            layer.composite(pm, opacity, None);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_byline(
        &mut self,
        p: &Project,
        layer: &mut Layer,
        x: f32,
        top: f32,
        max_w: f32,
        name: &str,
        role: &str,
        c: &ToneColors,
        fg: Rgba,
        text_op: f32,
    ) {
        let st = &p.theme.header;
        let upper = p.theme.layout.uppercase;
        let line_h = 30.0;
        let gap = 15.0;
        let chip_text = p.theme.logo.chip_text.clone();
        let chip = self.shape_style(&chip_text, &st.chip, st.chip.size, false);
        let chip_w = if chip_text.is_empty() { 0.0 } else { chip.width + 16.0 };
        let fixed = 3.0 + chip_w + gap * if chip_w > 0.0 { 3.0 } else { 2.0 };
        let name_s = self.fitted(name, &st.byline_name, st.byline_name.size, false, (max_w - fixed) * 0.5);
        let mut cx = x;
        self.line(&mut layer.pm, layer.tf, &name_s, cx, top, line_h, fg);
        cx += name_s.width + gap;
        fill(&mut layer.pm, layer.tf, R::new(cx, top + 3.0, 3.0, 24.0), c.byline_divider.with_alpha_mul(text_op));
        cx += 3.0 + gap;
        if chip_w > 0.0 {
            let chip_bg = c.panel_fg.with_alpha_mul(text_op);
            fill(&mut layer.pm, layer.tf, R::new(cx, top + 1.5, chip_w, 27.0), chip_bg);
            self.line(&mut layer.pm, layer.tf, &chip, cx + 8.0, top + 1.5, 27.0, c.panel_bg.with_alpha_mul(text_op));
            cx += chip_w + gap;
        }
        let role_s = self.fitted(role, &st.byline_role, st.byline_role.size, false, x + max_w - cx);
        self.line(&mut layer.pm, layer.tf, &role_s, cx, top, line_h, fg);
        let _ = upper;
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_speakers(
        &mut self,
        p: &Project,
        layer: &mut Layer,
        area: R,
        speakers: &[(String, String, f32)],
        location: Option<&(String, Vec<String>)>,
        active: &[f32],
        c: &ToneColors,
        eq: [f32; 3],
    ) {
        let st = &p.theme.header;
        let upper = p.theme.layout.uppercase;
        let loc_w = if location.is_some() { st.location_width } else { 0.0 };
        let n = speakers.len().max(1) as f32;
        let cell_w = (area.w - loc_w) / n;
        for (i, (name, role, size)) in speakers.iter().enumerate() {
            let a = active.get(i).copied().unwrap_or(1.0).clamp(0.0, 1.0);
            let bg = c.panel_bg.lerp(c.speaker_active_bg, a);
            let fg = c.panel_fg.lerp(c.speaker_active_fg, a);
            let cell = R::new(area.x + i as f32 * cell_w, area.y, cell_w, area.h);
            fill(&mut layer.pm, layer.tf, cell, bg);
            if i > 0 && st.speaker_divider_px > 0.0 {
                fill(&mut layer.pm, layer.tf, R::new(cell.x, cell.y, st.speaker_divider_px, cell.h), c.speaker_divider);
            }
            let eq_w = if st.equalizer && a > 0.5 { 18.0 + 3.0 * 6.0 + 2.0 * 4.0 } else { 0.0 };
            let text_w = (cell.w - 2.0 * st.speaker_pad_x - eq_w).max(0.0);
            let name_lh = size * st.speaker_name.line_height;
            let role_lh = 30.0;
            let has_role = !role.trim().is_empty();
            let block = name_lh + if has_role { 2.0 + role_lh } else { 0.0 };
            let top = cell.y + (cell.h - block) / 2.0;
            let x = cell.x + st.speaker_pad_x;
            let ns = self.fitted(name, &st.speaker_name, *size, upper, text_w);
            self.line(&mut layer.pm, layer.tf, &ns, x, top, name_lh, fg);
            if has_role {
                let rs = self.fitted(role, &st.speaker_role, st.speaker_role.size, false, text_w);
                self.line(&mut layer.pm, layer.tf, &rs, x, top + name_lh + 2.0, role_lh, fg.with_alpha_mul(0.85));
            }
            if eq_w > 0.0 {
                let bx = cell.right() - st.speaker_pad_x - (3.0 * 6.0 + 2.0 * 4.0);
                let base_y = cell.y + (cell.h + 34.0) / 2.0;
                for (j, lv) in eq.iter().enumerate() {
                    let hgt = 8.0 + 26.0 * lv.clamp(0.0, 1.0);
                    fill_round(
                        &mut layer.pm,
                        layer.tf,
                        R::new(bx + j as f32 * 10.0, base_y - hgt, 6.0, hgt),
                        [2.0; 4],
                        fg,
                    );
                }
            }
        }
        if let Some((label, lines)) = location {
            let r = R::new(area.right() - loc_w, area.y, loc_w, area.h);
            fill(&mut layer.pm, layer.tf, r, c.location_bg);
            let lab = self.fitted(label, &st.location_label, st.location_label.size, true, loc_w - 54.0);
            let lh = st.location.size * st.location.line_height;
            let block = 24.0 + 2.0 + lines.len() as f32 * lh;
            let mut y = r.y + (r.h - block) / 2.0;
            self.line(&mut layer.pm, layer.tf, &lab, r.x + 27.0, y, 24.0, c.location_fg);
            y += 26.0;
            for l in lines {
                let s = self.text.shape(l, &st.location.font, st.location.size, st.location.tracking);
                self.line(&mut layer.pm, layer.tf, &s, r.x + 27.0, y, lh, c.location_fg);
                y += lh;
            }
        }
    }

    // -------------------------------------------------------------- bug

    fn bug_parts(th: &Theme, cfg: &Configuration) -> (bool, bool, bool) {
        let tag = cfg.bug.show_tag && !cfg.bug.tag.trim().is_empty();
        let info = !parse::lines(&cfg.bug.info).is_empty();
        let logo = cfg.bug.logo != LogoMode::None;
        let _ = th;
        (tag, logo || info, info)
    }

    fn bug_height(&self, th: &Theme, cfg: &Configuration) -> f32 {
        if !cfg.bug.show {
            return 0.0;
        }
        let (tag, bx, _) = Self::bug_parts(th, cfg);
        (if tag { th.bug.tag_height } else { 0.0 }) + if bx { th.bug.box_height } else { 0.0 }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_bug(
        &mut self,
        p: &Project,
        cfg: &Configuration,
        b: &timing::BugState,
        r: R,
        tf: Transform,
        opacity: f32,
        k: f32,
        pm: &mut Pixmap,
    ) {
        if opacity <= 0.0 || r.h <= 0.0 {
            return;
        }
        let th = &p.theme;
        let bs = &th.bug;
        let c = th.colors(Tone::Standard);
        let rad = th.layout.radius;
        let upper = th.layout.uppercase;
        let (has_tag, has_box, has_info) = Self::bug_parts(th, cfg);
        let Some(mut layer) = Layer::new(tf, r, (pm.width(), pm.height())) else { return };
        let ltf = layer.tf;
        let mut y = r.y;
        if has_tag {
            let tr = R::new(r.x, y, r.w, bs.tag_height);
            let radii = [rad, rad, if has_box { 0.0 } else { rad }, if has_box { 0.0 } else { rad }];
            fill_round(&mut layer.pm, ltf, tr, radii, c.bug_tag_bg);
            if th.layout.edges {
                fill(&mut layer.pm, ltf, R::new(tr.x, tr.y, tr.w, th.layout.tab_edge_px), c.bug_tag_edge);
            }
            let dot = if cfg.bug.pulse { bs.pulse_dot } else { 0.0 };
            let gap = if dot > 0.0 { 9.0 } else { 0.0 };
            let txt = self.fitted(&cfg.bug.tag, &bs.tag, bs.tag.size, upper, tr.w - 12.0 - dot - gap);
            let total = dot + gap + txt.width;
            let x = tr.x + (tr.w - total) / 2.0;
            if dot > 0.0 {
                let mut pb = PathBuilder::new();
                pb.push_circle(x + dot / 2.0, tr.y + tr.h / 2.0, dot / 2.0);
                if let Some(path) = pb.finish() {
                    layer.pm.fill_path(
                        &path,
                        &paint(c.bug_tag_fg.with_alpha_mul(b.pulse)),
                        FillRule::Winding,
                        ltf,
                        None,
                    );
                }
            }
            self.line(&mut layer.pm, ltf, &txt, x + dot + gap, tr.y, tr.h, c.bug_tag_fg);
            y += bs.tag_height;
        }
        if has_box {
            let br = R::new(r.x, y, r.w, bs.box_height);
            let radii = [if has_tag { 0.0 } else { rad }, if has_tag { 0.0 } else { rad }, rad, rad];
            fill_round(&mut layer.pm, ltf, br, radii, c.bug_box_bg);
            let edge = if th.layout.edges { th.layout.edge_px } else { 0.0 };
            if edge > 0.0 {
                fill(&mut layer.pm, ltf, R::new(br.x, br.bottom() - edge, br.w, edge), c.bug_box_edge);
            }
            // Column: logo, then info window; centered in the box above the edge.
            let logo_h = match cfg.bug.logo {
                LogoMode::Badge => {
                    if has_info {
                        bs.logo_size
                    } else {
                        bs.logo_size_alone
                    }
                }
                LogoMode::Text => {
                    let size = if has_info { bs.logo_text.size } else { bs.logo_text.size * 1.25 };
                    size * 1.3
                }
                LogoMode::None => 0.0,
            };
            let info_h = if has_info { bs.info_row_height } else { 0.0 };
            let gap = if logo_h > 0.0 && info_h > 0.0 { 2.0 } else { 0.0 };
            let block = logo_h + gap + info_h;
            let mut cy = br.y + (br.h - edge - block) / 2.0;
            match cfg.bug.logo {
                LogoMode::Badge => {
                    let px = (logo_h * k).round().max(1.0) as u32;
                    if let Some(logo) = self.logo.get(&th.logo.source, px, &mut self.text) {
                        let s = logo_h / px as f32;
                        let lt = ltf.pre_translate(br.x + (br.w - logo_h) / 2.0, cy).pre_scale(s, s);
                        let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
                        layer.pm.draw_pixmap(0, 0, logo.as_ref(), &paint, lt, None);
                    }
                }
                LogoMode::Text => {
                    let size = if has_info { bs.logo_text.size } else { bs.logo_text.size * 1.25 };
                    let txt = self.fitted(&th.logo.chip_text, &bs.logo_text, size, false, 156.0 - 24.0);
                    let w = txt.width + 24.0;
                    let x = br.x + (br.w - w) / 2.0;
                    fill(&mut layer.pm, ltf, R::new(x, cy, w, logo_h), c.logo_chip_bg);
                    self.line(&mut layer.pm, ltf, &txt, x + 12.0, cy, logo_h, c.logo_chip_fg);
                }
                LogoMode::None => {}
            }
            cy += logo_h + gap;
            if has_info {
                let rows = parse::lines(&cfg.bug.info);
                let window = R::new(br.x, cy, br.w, info_h);
                let lsize = layer.size();
                if let Some(mut wl) = Layer::new(ltf, window, lsize) {
                    let n = rows.len();
                    let pos = b.info_pos.max(0.0);
                    let first = pos.floor() as usize;
                    for j in first..=first + 1 {
                        let text = &rows[j % n];
                        let ry = cy + (j as f32 - pos) * info_h;
                        let s = self.fitted(text, &bs.info, bs.info.size, upper, br.w - 12.0);
                        let x = br.x + (br.w - s.width) / 2.0;
                        self.line(&mut wl.pm, wl.tf, &s, x, ry, info_h, c.bug_info_fg);
                    }
                    wl.composite(&mut layer.pm, 1.0, None);
                }
            }
        }
        layer.composite(pm, opacity, None);
    }

    // -------------------------------------------------------------- crawl

    fn crawl_items(&mut self, th: &Theme, cfg: &Configuration) -> Vec<Shaped> {
        let cs = &th.crawl;
        parse::lines(&cfg.crawl.items)
            .iter()
            .map(|t| self.shape_style(t, &cs.text, cs.text.size, th.layout.uppercase))
            .collect()
    }

    fn separator_width(cs: &CrawlStyle) -> f32 {
        match cs.separator {
            SeparatorShape::None => 0.0,
            SeparatorShape::Bar => (cs.separator_size / 3.0).max(1.0),
            _ => cs.separator_size,
        }
    }

    /// Width of one pass of the crawl items in reference pixels (for loop planning).
    pub fn crawl_pass_width(&mut self, th: &Theme, cfg: &Configuration) -> f64 {
        let items = self.crawl_items(th, cfg);
        let cs = &th.crawl;
        let sep = Self::separator_width(cs);
        let gaps = if sep > 0.0 { 2.0 * cs.item_gap } else { cs.item_gap };
        let w: f32 = items.iter().map(|s| s.width + gaps + sep).sum();
        // Content units → reference px
        (w * th.layout.scale) as f64
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_crawl(
        &mut self,
        p: &Project,
        cfg: &Configuration,
        distance: f64,
        r: R,
        edge: f32,
        tf: Transform,
        opacity: f32,
        pm: &mut Pixmap,
    ) {
        if opacity <= 0.0 {
            return;
        }
        let th = &p.theme;
        let cs = &th.crawl;
        let c = th.colors(Tone::Standard);
        let rad = th.layout.radius;
        let upper = th.layout.uppercase;
        let bounds = (pm.width(), pm.height());
        // Whole crawl (box + tag + edge) as one layer so fades are clean.
        let whole = R::new(r.x, r.y, r.w, r.h + edge);
        let Some(mut layer) = Layer::new(tf, whole, bounds) else { return };
        let ltf = layer.tf;
        let tag_text = apply_case(cfg.crawl.tag.trim(), upper);
        let tag = (!tag_text.is_empty()).then(|| {
            let s = self.text.shape(&tag_text, &cs.tag.font, cs.tag.size, cs.tag.tracking);
            let w = (s.width + 2.0 * cs.tag_pad_x).max(cs.tag_min_width).min(r.w * 0.5);
            (s, w)
        });
        let box_w = r.w - tag.as_ref().map(|t| t.1 + th.layout.column_gap).unwrap_or(0.0);
        let bx = R::new(r.x, r.y, box_w, r.h);
        let radii = [rad; 4];
        if let Some(mut cl) = Layer::new(ltf, bx, layer.size()) {
            let ctf = cl.tf;
            fill_round(&mut cl.pm, ctf, bx, radii, c.crawl_bg);
            let items = self.crawl_items(th, cfg);
            let sep = Self::separator_width(cs);
            let gaps = if sep > 0.0 { 2.0 * cs.item_gap } else { cs.item_gap };
            let pass: f32 = items.iter().map(|s| s.width + gaps + sep).sum();
            if pass > 0.0 && !items.is_empty() {
                // Distance is in reference px; convert to content units.
                let d = (distance / th.layout.scale.max(0.01) as f64).rem_euclid(pass as f64) as f32;
                let mut x = if cs.leftward { bx.x - d } else { bx.x + d - pass };
                let cy = bx.y + bx.h / 2.0;
                let mut guard = 0;
                while x < bx.right() && guard < 100_000 {
                    for s in &items {
                        x += cs.item_gap;
                        if x < bx.right() && x + s.width > bx.x {
                            self.line(&mut cl.pm, ctf, s, x, bx.y, bx.h, c.crawl_fg);
                        }
                        x += s.width;
                        if sep > 0.0 {
                            x += cs.item_gap;
                            if x < bx.right() && x + sep > bx.x {
                                draw_separator(&mut cl.pm, ctf, cs, x, cy, c.crawl_separator);
                            }
                            x += sep;
                        }
                        guard += 1;
                    }
                }
            }
            round_mask(&mut cl, bx, radii);
            cl.composite(&mut layer.pm, 1.0, None);
        }
        if let Some((s, w)) = tag {
            let tr = R::new(r.right() - w, r.y, w, r.h);
            fill_round(&mut layer.pm, ltf, tr, radii, c.crawl_tag_bg);
            let fit = if s.width > w - 2.0 * cs.tag_pad_x {
                self.fitted(&tag_text, &cs.tag, cs.tag.size, false, w - 2.0 * cs.tag_pad_x)
            } else {
                s
            };
            self.line(&mut layer.pm, ltf, &fit, tr.x + (w - fit.width) / 2.0, tr.y, tr.h, c.crawl_tag_fg);
        }
        if edge > 0.0 {
            fill(&mut layer.pm, ltf, R::new(r.x, r.bottom(), r.w, edge), c.crawl_edge);
        }
        layer.composite(pm, opacity, None);
    }
}

fn draw_separator(pm: &mut Pixmap, tf: Transform, cs: &CrawlStyle, x: f32, cy: f32, color: Rgba) {
    let s = cs.separator_size;
    match cs.separator {
        SeparatorShape::None => {}
        SeparatorShape::Square => fill(pm, tf, R::new(x, cy - s / 2.0, s, s), color),
        SeparatorShape::Bar => {
            let w = (s / 3.0).max(1.0);
            fill(pm, tf, R::new(x, cy - s * 0.8, w, s * 1.6), color)
        }
        SeparatorShape::Circle => {
            let mut pb = PathBuilder::new();
            pb.push_circle(x + s / 2.0, cy, s / 2.0);
            if let Some(path) = pb.finish() {
                pm.fill_path(&path, &paint(color), FillRule::Winding, tf, None);
            }
        }
        SeparatorShape::Diamond => {
            let mut pb = PathBuilder::new();
            pb.move_to(x + s / 2.0, cy - s / 2.0);
            pb.line_to(x + s, cy);
            pb.line_to(x + s / 2.0, cy + s / 2.0);
            pb.line_to(x, cy);
            pb.close();
            if let Some(path) = pb.finish() {
                pm.fill_path(&path, &paint(color), FillRule::Winding, tf, None);
            }
        }
    }
}
