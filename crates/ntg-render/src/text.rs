//! Text shaping and drawing.
//!
//! Shaping uses cosmic-text (HarfRust); glyphs are drawn as unhinted vector
//! outlines through tiny-skia so text can move and scale smoothly at any
//! resolution. Glyphs without outlines (bitmap emoji) fall back to swash images.

use ntg_core::Rgba;
use ntg_core::model::{FontSpec, TextStyle};
use ntg_fonts::FontLibrary;
use ntg_fonts::cosmic_text::{
    self as ct, Attrs, Buffer, CacheKey, CacheKeyFlags, Family, Metrics, Shaping, Style, SwashContent, Weight, Wrap,
};
use resvg::tiny_skia::{self as sk, FillRule, Paint, Path, PathBuilder, Pixmap, PixmapMut, PixmapPaint, Transform};
use std::collections::HashMap;

/// Outlines are extracted at this size and scaled by transform.
const OUTLINE_SIZE: f32 = 1000.0;
const MAX_SHAPE_CACHE: usize = 20_000;

#[derive(Clone, Debug)]
pub struct Glyph {
    pub font_id: ct::fontdb::ID,
    pub glyph_id: u16,
    pub weight: Weight,
    pub flags: CacheKeyFlags,
    /// Pen position in layout units (relative to the run start, baseline at 0).
    pub x: f32,
    pub y: f32,
    pub size: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Shaped {
    pub glyphs: Vec<Glyph>,
    pub width: f32,
    /// Ascent and descent of the primary font, in layout units (positive).
    pub ascent: f32,
    pub descent: f32,
}

impl Shaped {
    pub fn is_empty(&self) -> bool {
        self.glyphs.is_empty()
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct ShapeKey {
    text: String,
    family: String,
    weight: u16,
    italic: bool,
    size: u32,
    tracking: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct OutlineKey {
    font: ct::fontdb::ID,
    glyph: u16,
    weight: u16,
    flags: u32,
}

pub struct TextEngine {
    pub fonts: FontLibrary,
    shapes: HashMap<ShapeKey, Shaped>,
    outlines: HashMap<OutlineKey, Option<Path>>,
    generation: u64,
}

/// Uppercases text when the theme asks for it (Unicode-aware).
pub fn apply_case(text: &str, upper: bool) -> String {
    if upper { text.to_uppercase() } else { text.to_string() }
}

impl TextEngine {
    pub fn new(fonts: FontLibrary) -> Self {
        let generation = fonts.generation();
        Self { fonts, shapes: HashMap::new(), outlines: HashMap::new(), generation }
    }

    fn check_generation(&mut self) {
        if self.fonts.generation() != self.generation {
            self.shapes.clear();
            self.outlines.clear();
            self.generation = self.fonts.generation();
        }
    }

    pub fn clear_caches(&mut self) {
        self.shapes.clear();
        self.outlines.clear();
    }

    /// Shapes a single line of text (no wrapping).
    pub fn shape(&mut self, text: &str, font: &FontSpec, size: f32, tracking: f32) -> Shaped {
        self.check_generation();
        let size = if size.is_finite() { size.clamp(0.5, 2000.0) } else { 16.0 };
        let key = ShapeKey {
            text: text.to_string(),
            family: font.family.clone(),
            weight: font.weight,
            italic: font.italic,
            size: size.to_bits(),
            tracking: tracking.to_bits(),
        };
        if let Some(s) = self.shapes.get(&key) {
            return s.clone();
        }
        let shaped = self.shape_uncached(text, font, size, tracking);
        if self.shapes.len() > MAX_SHAPE_CACHE {
            self.shapes.clear();
        }
        self.shapes.insert(key, shaped.clone());
        shaped
    }

    fn shape_uncached(&mut self, text: &str, font: &FontSpec, size: f32, tracking: f32) -> Shaped {
        if text.is_empty() {
            let (a, d) = self.font_metrics(font, size);
            return Shaped { glyphs: Vec::new(), width: 0.0, ascent: a, descent: d };
        }
        let fs = &mut self.fonts.fs;
        let metrics = Metrics::new(size, size * 1.2);
        let mut buf = Buffer::new(fs, metrics);
        buf.set_wrap(Wrap::None);
        buf.set_size(None, None);
        let attrs = Attrs::new()
            .family(Family::Name(&font.family))
            .weight(Weight(font.weight))
            .style(if font.italic { Style::Italic } else { Style::Normal })
            .letter_spacing(if tracking.is_finite() { tracking } else { 0.0 });
        // Line breaks inside a single-line field are flattened to spaces.
        let flat: String = text.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect();
        buf.set_text(&flat, &attrs, Shaping::Advanced, None);
        buf.shape_until_scroll(fs, true);
        let mut glyphs = Vec::new();
        let mut width: f32 = 0.0;
        let mut line_y = None;
        for run in buf.layout_runs() {
            let base = *line_y.get_or_insert(run.line_y);
            for g in run.glyphs {
                glyphs.push(Glyph {
                    font_id: g.font_id,
                    glyph_id: g.glyph_id,
                    weight: g.font_weight,
                    flags: g.cache_key_flags,
                    x: g.x + g.font_size * g.x_offset,
                    y: g.y - g.font_size * g.y_offset + (run.line_y - base),
                    size: g.font_size,
                });
            }
            width = width.max(run.line_w);
        }
        // Trailing letter-spacing isn't visible; remove it like browsers do.
        if !glyphs.is_empty() && tracking.is_finite() {
            width = (width - tracking * size).max(0.0);
        }
        let (ascent, descent) = self.font_metrics(font, size);
        Shaped { glyphs, width, ascent, descent }
    }

    /// Ascent/descent for the font that best matches `font`.
    pub fn font_metrics(&mut self, font: &FontSpec, size: f32) -> (f32, f32) {
        use ntg_fonts::fontdb;
        let fs = &mut self.fonts.fs;
        let query = fontdb::Query {
            families: &[fontdb::Family::Name(&font.family), fontdb::Family::SansSerif],
            weight: fontdb::Weight(font.weight),
            stretch: fontdb::Stretch::Normal,
            style: if font.italic { fontdb::Style::Italic } else { fontdb::Style::Normal },
        };
        let id = fs.db().query(&query).or_else(|| fs.db().faces().next().map(|f| f.id));
        if let Some(id) = id
            && let Some(f) = fs.get_font(id, Weight(font.weight))
        {
            let sw = f.as_swash();
            let mt = sw.metrics(&[]);
            let upm = mt.units_per_em.max(1) as f32;
            return (mt.ascent / upm * size, mt.descent.abs() / upm * size);
        }
        (size * 0.8, size * 0.2)
    }

    pub fn measure(&mut self, text: &str, style: &TextStyle, size: f32) -> f32 {
        self.shape(text, &style.font, size, style.tracking).width
    }

    /// Returns `text` shortened with an ellipsis so it fits `max_width`.
    pub fn ellipsize(&mut self, text: &str, style: &TextStyle, size: f32, max_width: f32) -> String {
        if max_width <= 0.0 {
            return String::new();
        }
        if self.measure(text, style, size) <= max_width {
            return text.to_string();
        }
        let chars: Vec<char> = text.chars().collect();
        let (mut lo, mut hi) = (0usize, chars.len());
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            let cand: String = chars[..mid].iter().collect::<String>().trim_end().to_string() + "…";
            if self.measure(&cand, style, size) <= max_width {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        if lo == 0 {
            let e = "…".to_string();
            return if self.measure(&e, style, size) <= max_width { e } else { String::new() };
        }
        chars[..lo].iter().collect::<String>().trim_end().to_string() + "…"
    }

    /// Greedy word wrap into at most `max_lines`; the last line is ellipsized.
    pub fn wrap(&mut self, text: &str, style: &TextStyle, size: f32, max_width: f32, max_lines: usize) -> Vec<String> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let mut lines: Vec<String> = Vec::new();
        let mut cur = String::new();
        let mut i = 0;
        while i < words.len() {
            let w = words[i];
            let cand = if cur.is_empty() { w.to_string() } else { format!("{cur} {w}") };
            if self.measure(&cand, style, size) <= max_width || cur.is_empty() {
                if cur.is_empty() && self.measure(&cand, style, size) > max_width && lines.len() + 1 < max_lines {
                    // A single word longer than the line: break it by characters.
                    let (head, tail) = self.split_to_fit(w, style, size, max_width);
                    lines.push(head);
                    if tail.is_empty() {
                        i += 1;
                    } else {
                        let rest: Vec<&str> =
                            std::iter::once(tail.as_str()).chain(words[i + 1..].iter().copied()).collect();
                        let joined = rest.join(" ");
                        let mut more = self.wrap(&joined, style, size, max_width, max_lines - lines.len());
                        lines.append(&mut more);
                        return lines;
                    }
                    continue;
                }
                cur = cand;
                i += 1;
            } else {
                lines.push(std::mem::take(&mut cur));
                if lines.len() + 1 == max_lines {
                    let rest = words[i..].join(" ");
                    lines.push(self.ellipsize(&rest, style, size, max_width));
                    return lines;
                }
            }
        }
        if !cur.is_empty() {
            if lines.len() + 1 >= max_lines && self.measure(&cur, style, size) > max_width {
                let e = self.ellipsize(&cur, style, size, max_width);
                lines.push(e);
            } else {
                lines.push(cur);
            }
        }
        lines.truncate(max_lines.max(1));
        lines
    }

    fn split_to_fit(&mut self, word: &str, style: &TextStyle, size: f32, max_width: f32) -> (String, String) {
        let chars: Vec<char> = word.chars().collect();
        let mut n = chars.len();
        while n > 1 && self.measure(&chars[..n].iter().collect::<String>(), style, size) > max_width {
            n -= 1;
        }
        (chars[..n].iter().collect(), chars[n..].iter().collect())
    }

    fn outline(&mut self, g: &Glyph) -> Option<Path> {
        let key = OutlineKey { font: g.font_id, glyph: g.glyph_id, weight: g.weight.0, flags: g.flags.bits() };
        if let Some(p) = self.outlines.get(&key) {
            return p.clone();
        }
        let (ck, _, _) = CacheKey::new(
            g.font_id,
            g.glyph_id,
            OUTLINE_SIZE,
            (0.0, 0.0),
            g.weight,
            g.flags | CacheKeyFlags::DISABLE_HINTING,
        );
        let path = self.fonts.swash.get_outline_commands_uncached(&mut self.fonts.fs, ck).and_then(|cmds| {
            use ct::Command;
            let mut pb = PathBuilder::new();
            for c in cmds.iter() {
                match *c {
                    Command::MoveTo(p) => pb.move_to(p.x, -p.y),
                    Command::LineTo(p) => pb.line_to(p.x, -p.y),
                    Command::QuadTo(a, p) => pb.quad_to(a.x, -a.y, p.x, -p.y),
                    Command::CurveTo(a, b, p) => pb.cubic_to(a.x, -a.y, b.x, -b.y, p.x, -p.y),
                    Command::Close => pb.close(),
                }
            }
            pb.finish()
        });
        if self.outlines.len() > MAX_SHAPE_CACHE {
            self.outlines.clear();
        }
        self.outlines.insert(key, path.clone());
        path
    }

    /// Draws shaped text with its baseline origin at `(x, y)` in the space
    /// described by `tf` (layout units → pixels).
    pub fn draw(&mut self, pm: &mut PixmapMut, shaped: &Shaped, x: f32, y: f32, color: Rgba, tf: Transform) {
        if color.a == 0 || shaped.glyphs.is_empty() {
            return;
        }
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.r, color.g, color.b, color.a);
        paint.anti_alias = true;
        for g in &shaped.glyphs {
            let s = g.size / OUTLINE_SIZE;
            let gt = tf.pre_translate(x + g.x, y + g.y).pre_scale(s, s);
            match self.outline(g) {
                Some(path) => {
                    pm.fill_path(&path, &paint, FillRule::Winding, gt, None);
                }
                None => self.draw_bitmap_glyph(pm, g, x, y, color, tf),
            }
        }
    }

    fn draw_bitmap_glyph(&mut self, pm: &mut PixmapMut, g: &Glyph, x: f32, y: f32, color: Rgba, tf: Transform) {
        // Render at the on-screen pixel size, then place with the transform.
        let px_scale = (tf.sx * tf.sx + tf.ky * tf.ky).sqrt().max(0.01);
        let px_size = (g.size * px_scale).clamp(1.0, 1000.0);
        let (ck, _, _) = CacheKey::new(g.font_id, g.glyph_id, px_size, (0.0, 0.0), g.weight, g.flags);
        let Some(img) = self.fonts.swash.get_image_uncached(&mut self.fonts.fs, ck) else { return };
        let (w, h) = (img.placement.width, img.placement.height);
        if w == 0 || h == 0 {
            return;
        }
        let Some(mut glyph_pm) = Pixmap::new(w, h) else { return };
        let data = glyph_pm.data_mut();
        match img.content {
            SwashContent::Color => {
                for (i, px) in img.data.chunks_exact(4).enumerate() {
                    let a = px[3] as u16;
                    data[i * 4] = ((px[0] as u16 * a) / 255) as u8;
                    data[i * 4 + 1] = ((px[1] as u16 * a) / 255) as u8;
                    data[i * 4 + 2] = ((px[2] as u16 * a) / 255) as u8;
                    data[i * 4 + 3] = px[3];
                }
            }
            SwashContent::Mask => {
                for (i, &m) in img.data.iter().enumerate() {
                    let a = (m as u16 * color.a as u16 / 255) as u8;
                    data[i * 4] = ((color.r as u16 * a as u16) / 255) as u8;
                    data[i * 4 + 1] = ((color.g as u16 * a as u16) / 255) as u8;
                    data[i * 4 + 2] = ((color.b as u16 * a as u16) / 255) as u8;
                    data[i * 4 + 3] = a;
                }
            }
            SwashContent::SubpixelMask => return,
        }
        let inv = 1.0 / px_scale;
        let gt = tf
            .pre_translate(x + g.x, y + g.y)
            .pre_scale(inv, inv)
            .pre_translate(img.placement.left as f32, -img.placement.top as f32);
        let paint = PixmapPaint { quality: sk::FilterQuality::Bilinear, ..Default::default() };
        pm.draw_pixmap(0, 0, glyph_pm.as_ref(), &paint, gt, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> TextEngine {
        TextEngine::new(FontLibrary::bundled_only())
    }

    fn style() -> TextStyle {
        TextStyle::new(FontSpec::new("Oswald", 600), 56.0, 0.0)
    }

    #[test]
    fn measures_scale_with_size() {
        let mut e = engine();
        let a = e.measure("BREAKING NEWS", &style(), 28.0);
        let b = e.measure("BREAKING NEWS", &style(), 56.0);
        assert!(a > 50.0, "{a}");
        assert!((b / a - 2.0).abs() < 0.02, "{a} {b}");
        assert_eq!(e.measure("", &style(), 56.0), 0.0);
    }

    #[test]
    fn tracking_widens() {
        let mut e = engine();
        let s0 = e.shape("NORTHWOOD", &FontSpec::new("Roboto Condensed", 700), 20.0, 0.0).width;
        let s1 = e.shape("NORTHWOOD", &FontSpec::new("Roboto Condensed", 700), 20.0, 0.1).width;
        // 9 glyphs, 8 visible gaps of 2px
        assert!((s1 - s0 - 16.0).abs() < 0.5, "{s0} {s1}");
    }

    #[test]
    fn ellipsis_fits() {
        let mut e = engine();
        let st = style();
        let t = "A very long headline that will certainly not fit in a small box";
        let s = e.ellipsize(t, &st, 56.0, 300.0);
        assert!(s.ends_with('…'));
        assert!(e.measure(&s, &st, 56.0) <= 300.0);
        assert_eq!(e.ellipsize("Hi", &st, 56.0, 1000.0), "Hi");
        assert_eq!(e.ellipsize("Hi", &st, 56.0, 0.0), "");
    }

    #[test]
    fn wrap_two_lines() {
        let mut e = engine();
        let st = style();
        let t = "Heavy rain expected this afternoon lunch moves indoors and all outdoor practices are cancelled until further notice";
        let lines = e.wrap(t, &st, 48.0, 900.0, 2);
        assert_eq!(lines.len(), 2);
        for l in &lines {
            assert!(e.measure(l, &st, 48.0) <= 900.0, "{l}");
        }
        assert!(lines[1].ends_with('…'));
        let long_word = "Supercalifragilisticexpialidocious".repeat(4);
        let lines = e.wrap(&long_word, &st, 48.0, 400.0, 2);
        assert!(lines.len() <= 2);
    }

    #[test]
    fn missing_family_falls_back() {
        let mut e = engine();
        let w = e.shape("Hello", &FontSpec::new("No Such Font", 400), 20.0, 0.0).width;
        assert!(w > 0.0);
    }
}
