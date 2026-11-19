//! Logos: the built-in NTV badge (fully parametric), imported SVGs, and
//! imported PNG/JPEG images. Rasterized logos are cached per pixel size.

use crate::text::TextEngine;
use base64::Engine as _;
use ntg_core::model::{BuiltinLogo, LogoSource, TextStyle};
use resvg::tiny_skia::{Pixmap, PixmapPaint, Transform};
use resvg::usvg;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, OnceLock};

const N_PATH: &str = "M41.113,47.22c0-.663.084-1.41.249-2.24.168-.83.636-1.244,1.41-1.244s1.755.443,2.946,1.327c1.188.885,2.448,2.144,3.774,3.774,1.326,1.631,2.655,3.623,3.981,5.972,1.326,2.351,2.529,4.991,3.609,7.921,1.077,2.932,1.947,6.125,2.613,9.58.663,3.457.993,7.092.993,10.908,0,2.544-.288,5.13-.87,7.755-.579,2.627-1.41,5.018-2.487,7.175-1.08,2.157-2.406,3.914-3.981,5.267-1.578,1.356-3.39,2.033-5.433,2.033-1.605,0-3.21-.759-4.812-2.28-1.605-1.521-3.165-3.429-4.686-5.724-1.521-2.294-2.945-4.769-4.272-7.424-1.326-2.654-2.544-5.129-3.65-7.424-1.107-2.294-2.06-4.201-2.861-5.723-.803-1.52-1.398-2.281-1.784-2.281-.167,0-.36.139-.581.415-.222.277-.416.746-.581,1.41-.113.332-.195,1.051-.249,2.156-.056,1.107-.125,2.42-.209,3.94-.083,1.521-.165,3.18-.248,4.977-.084,1.797-.167,3.554-.249,5.267-.084,1.715-.195,3.305-.333,4.769-.138,1.467-.263,2.613-.372,3.443l-.084.581c-.111.665-.278,1.41-.497,2.24-.222.83-.513,1.619-.872,2.364-.36.747-.83,1.37-1.41,1.866-.581.498-1.286.747-2.115.747-1.328,0-2.406-.498-3.236-1.493-.83-.996-1.493-2.184-1.991-3.567-.498-1.382-.83-2.82-.995-4.313-.167-1.494-.249-2.738-.249-3.734,0-1.437.11-3.401.332-5.889.221-2.489.567-5.184,1.037-8.087s1.037-5.847,1.701-8.834c.663-2.986,1.41-5.695,2.24-8.129.83-2.432,1.755-4.409,2.778-5.93,1.023-1.52,2.142-2.281,3.36-2.281.83,0,1.784.526,2.861,1.576,1.079,1.051,2.253,2.447,3.525,4.189,1.272,1.742,2.613,3.732,4.023,5.972s2.862,4.535,4.355,6.885c1.493,2.351,2.987,4.659,4.481,6.926,1.491,2.268,2.985,4.313,4.479,6.138.33.332.579.636.744.912.168.278.303.414.417.414.495,0,.786-.359.87-1.077s.123-1.797.123-3.236c0-2.543-.081-4.823-.249-6.842-.165-2.018-.399-3.899-.705-5.641-.303-1.742-.678-3.428-1.119-5.06-.444-1.631-.939-3.331-1.491-5.101-.555-1.769-1.149-3.677-1.785-5.723-.636-2.045-1.284-4.367-1.95-6.968l-.498-1.991v-.664Z";
const T_PATH: &str = "M76.288,98.356c.332-3.069.498-6.233.498-9.497,0-2.709-.083-5.322-.249-7.838-.167-2.517-.414-5.004-.747-7.466-.332-2.46-.759-4.921-1.286-7.382-.525-2.46-1.146-5.018-1.866-7.673h-.995c-1.439,0-3.249-.137-5.433-.415-2.184-.276-4.299-.815-6.347-1.618-2.045-.801-3.801-1.921-5.267-3.359-1.464-1.437-2.198-3.345-2.198-5.723,0-3.04.387-5.446,1.161-7.216.776-1.769,1.742-3.11,2.903-4.023,1.161-.912,2.406-1.506,3.734-1.783,1.326-.277,2.544-.415,3.65-.415,2.046,0,3.885.387,5.516,1.161,1.632.775,3.098,1.7,4.397,2.779,1.299,1.078,2.447,2.171,3.441,3.276.996,1.107,1.854,2.019,2.573,2.738,3.429-.498,6.594-1.23,9.497-2.198,2.903-.967,5.765-2.613,8.585-4.935.278-.221.444-.623.498-1.203.056-.581.098-1.161.125-1.742.029-.581.125-1.091.29-1.535.167-.443.527-.664,1.079-.664.609.221,1.134.622,1.577,1.203.443.581.788,1.231,1.037,1.949.249.72.429,1.452.539,2.198.113.746.167,1.397.167,1.949,0,3.263-1.452,6.221-4.355,8.875s-7.202,5.116-12.899,7.383c.72,2.213,1.37,4.41,1.95,6.594.581,2.186,1.079,4.52,1.493,7.009.416,2.488.747,5.183.996,8.088.249,2.903.374,6.125.374,9.663,0,1.272-.029,2.654-.084,4.146-.054,1.494-.192,2.987-.414,4.479-.221,1.494-.512,2.945-.872,4.356-.359,1.41-.87,2.667-1.535,3.773-.332.554-.759,1.148-1.286,1.784-.525.636-1.119,1.23-1.784,1.784-.663.552-1.382,1.008-2.156,1.37-.774.359-1.548.539-2.324.539-1.271,0-2.169-.111-2.696-.332-.525-.222-1.175-.665-1.949-1.328.111-2.766.332-5.682.663-8.751ZM68.325,42.409c-.498-.718-1.121-1.299-1.866-1.742-.747-.443-1.577-.76-2.489-.954-.914-.194-1.784-.29-2.613-.29-.665,0-1.106.153-1.328.456-.221.305-.332.761-.332,1.369,0,.554.236,1.078.705,1.576.471.497,1.037.941,1.7,1.327.665.388,1.398.692,2.199.913.803.221,1.535.332,2.198.332.498,0,.954-.027,1.37-.083.414-.055.843-.138,1.286-.249-.056-1.05-.333-1.935-.83-2.654Z";
const V_PATH: &str = "M146.854,49.274c.407.665.688,1.317.841,1.956.154.64.255,1.241.306,1.802,0,.359-.012.742-.037,1.151-.026.41-.09.818-.192,1.228-1.785,3.477-5.495,8.649-7.357,11.742-1.862,3.094-3.661,6.187-5.395,9.28-1.734,3.094-3.354,6.264-4.858,9.51-1.505,3.248-2.819,6.738-3.941,10.469-.306,1.024-.726,2.225-1.262,3.605s-1.225,2.71-2.066,3.988c-.841,1.279-1.825,2.379-2.946,3.298-1.122.921-2.448,1.406-3.978,1.458-1.175.05-2.016-.193-2.525-.73-.511-.537-.841-1.419-.995-2.645-.154-4.039-.65-8.168-1.492-12.387-.843-4.218-1.99-8.346-3.444-12.385-1.453-4.039-3.213-7.912-5.279-11.62-2.066-3.707-4.349-7.095-6.848-10.163-.56-.46-1.071-1.009-1.53-1.648s-.74-1.391-.765-2.263c-.014-.46.166-.907.498-1.342s.861-.924,1.568-1.496c1.494-1.209,2.703-1.891,3.672-1.917.203-.005.36.02.459.076,2.655,1.517,4.846,3.631,6.887,5.829,2.04,2.199,3.876,4.678,5.508,7.44,1.631,2.761,3.124,5.803,4.476,9.127,1.35,3.325,2.614,6.929,3.787,10.814,1.58-4.295,3.124-7.963,4.628-11.005,1.504-3.042,2.908-5.611,4.209-7.708,1.301-2.096,2.486-3.796,3.557-5.1s3.877-4.226,4.642-4.993c1.785-1.789,3.366-3.157,4.743-4.103,1.377-.945,2.651-1.419,3.826-1.419h.688c.203,0,.408.051.613.153Z";
const CLOUD_PATH: &str = "M157.619,54.234c-.283,12.411-15.803,22.598-15.453,31.627-1.71,21.47,8.002,49.989-18.862,52.012-23.717-.031-80.428.03-91.257-.016-12.027-.614-18.264-9.846-18.033-20.967-22.866-4.282-8.903-79.472,14.977-68.233,7.246,4.739-1.229-16.892,17.111-13.823,6.129-11.536,22.196-13.963,33.64-4.516,2.811,2.12,6.144,3.149,8.817.691,11.95-20.348,30.619.257,22.135,15.96,4.326,2.362,8.616,15.733,13.102,9.017,9.178-15.429,33.556-25.54,33.824-1.752Z";

/// SVG for the built-in badge (without the season text, which is drawn with
/// the app's own text engine so it can use any installed font).
pub fn builtin_svg(b: &BuiltinLogo) -> String {
    let mut stops = String::new();
    for (o, c) in &b.gradient {
        stops.push_str(&format!(
            r#"<stop offset="{o}" stop-color="{}" stop-opacity="{}"/>"#,
            c.to_hex().chars().take(7).collect::<String>(),
            c.a as f32 / 255.0
        ));
    }
    let letters = b.letters.to_hex().chars().take(7).collect::<String>();
    let shadow = b.shadow.to_hex().chars().take(7).collect::<String>();
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 160 160" width="160" height="160">
<defs><radialGradient id="g" cx="80" cy="80.194" fx="80" fy="99.312" r="89.068" gradientTransform="translate(0 24.575) scale(1 .694)" gradientUnits="userSpaceOnUse">{stops}</radialGradient></defs>
<path fill="url(#g)" d="{CLOUD_PATH}"/>
<g fill="{shadow}" opacity="{so}" transform="translate(-2.013,1.251)"><path d="{N_PATH}"/><path d="{T_PATH}"/><path d="{V_PATH}"/></g>
<g fill="{letters}" fill-opacity="{lo}"><path d="{N_PATH}"/><path d="{T_PATH}"/><path d="{V_PATH}"/></g>
</svg>"##,
        so = b.shadow_opacity.clamp(0.0, 1.0),
        lo = b.letters.a as f32 / 255.0,
    )
}

fn usvg_options() -> &'static usvg::Options<'static> {
    static OPTS: OnceLock<usvg::Options<'static>> = OnceLock::new();
    OPTS.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        for (_, data) in ntg_fonts::BUNDLED {
            db.load_font_data(data.to_vec());
        }
        db.load_system_fonts();
        usvg::Options { fontdb: Arc::new(db), ..Default::default() }
    })
}

fn parse_svg(data: &str) -> Option<usvg::Tree> {
    // Bundled-only options are enough for the built-in badge (no text).
    let simple = usvg::Options::default();
    if !data.contains("<text") {
        return usvg::Tree::from_str(data, &simple).ok();
    }
    usvg::Tree::from_str(data, usvg_options()).ok()
}

fn render_tree(tree: &usvg::Tree, px: u32) -> Option<Pixmap> {
    let size = tree.size();
    let (w, h) = (size.width(), size.height());
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let s = px as f32 / w.max(h);
    let mut pm = Pixmap::new(px.max(1), px.max(1))?;
    // Center inside a square box.
    let tx = (px as f32 - w * s) / 2.0;
    let ty = (px as f32 - h * s) / 2.0;
    resvg::render(tree, Transform::from_row(s, 0.0, 0.0, s, tx, ty), &mut pm.as_mut());
    Some(pm)
}

fn render_image(b64: &str, px: u32) -> Option<Pixmap> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok()?;
    if bytes.len() > 50 * 1024 * 1024 {
        return None;
    }
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (iw, ih) = img.dimensions();
    if iw == 0 || ih == 0 || iw > 16384 || ih > 16384 {
        return None;
    }
    let mut src = Pixmap::new(iw, ih)?;
    for (dst, p) in src.data_mut().chunks_exact_mut(4).zip(img.pixels()) {
        let a = p[3] as u16;
        dst[0] = ((p[0] as u16 * a) / 255) as u8;
        dst[1] = ((p[1] as u16 * a) / 255) as u8;
        dst[2] = ((p[2] as u16 * a) / 255) as u8;
        dst[3] = p[3];
    }
    let mut pm = Pixmap::new(px.max(1), px.max(1))?;
    let s = px as f32 / iw.max(ih) as f32;
    let tx = (px as f32 - iw as f32 * s) / 2.0;
    let ty = (px as f32 - ih as f32 * s) / 2.0;
    let paint = PixmapPaint { quality: resvg::tiny_skia::FilterQuality::Bicubic, ..Default::default() };
    pm.draw_pixmap(0, 0, src.as_ref(), &paint, Transform::from_row(s, 0.0, 0.0, s, tx, ty), None);
    Some(pm)
}

#[derive(Default)]
pub struct LogoCache {
    key: Option<(u64, u32)>,
    pixmap: Option<Pixmap>,
}

fn source_hash(src: &LogoSource) -> u64 {
    let mut h = DefaultHasher::new();
    match src {
        LogoSource::Builtin(b) => {
            0u8.hash(&mut h);
            builtin_svg(b).hash(&mut h);
            b.show_season.hash(&mut h);
            b.season_text.hash(&mut h);
            b.season_font.hash(&mut h);
        }
        LogoSource::Svg { data, .. } => {
            1u8.hash(&mut h);
            data.hash(&mut h);
        }
        LogoSource::Image { base64, .. } => {
            2u8.hash(&mut h);
            base64.hash(&mut h);
        }
    }
    h.finish()
}

impl LogoCache {
    /// Square raster of the logo at `px` pixels (cached).
    pub fn get(&mut self, src: &LogoSource, px: u32, text: &mut TextEngine) -> Option<&Pixmap> {
        let px = px.clamp(1, 4096);
        let key = (source_hash(src), px);
        if self.key != Some(key) {
            self.pixmap = match src {
                LogoSource::Builtin(b) => {
                    let mut pm = parse_svg(&builtin_svg(b)).and_then(|t| render_tree(&t, px));
                    if let (Some(pm), true) = (pm.as_mut(), b.show_season && !b.season_text.trim().is_empty()) {
                        draw_season(pm, b, px, text);
                    }
                    pm
                }
                LogoSource::Svg { data, .. } => parse_svg(data).and_then(|t| render_tree(&t, px)),
                LogoSource::Image { base64, .. } => render_image(base64, px),
            };
            self.key = Some(key);
        }
        self.pixmap.as_ref()
    }
}

/// "SEASON 25" under the letters, as in the original SVG: 19px Fredoka 700,
/// 0.1em tracking, centered at (80, 130.817), squeezed to 80% width.
fn draw_season(pm: &mut Pixmap, b: &BuiltinLogo, px: u32, text: &mut TextEngine) {
    let style = TextStyle::new(b.season_font.clone(), 19.0, 0.1);
    let shaped = text.shape(&b.season_text, &style.font, style.size, style.tracking);
    let s = px as f32 / 160.0;
    let x = -shaped.width / 2.0;
    let base = Transform::from_row(s, 0.0, 0.0, s, 0.0, 0.0).pre_translate(80.0, 130.817).pre_scale(0.8, 1.0);
    let shadow = b.shadow.with_alpha_mul(0.48);
    let mut pmm = pm.as_mut();
    text.draw(&mut pmm, &shaped, x, 0.0, shadow, base.pre_translate(-1.238 / 0.8, 0.861));
    text.draw(&mut pmm, &shaped, x, 0.0, b.letters, base);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ntg_fonts::FontLibrary;

    #[test]
    fn builtin_renders() {
        let mut t = TextEngine::new(FontLibrary::bundled_only());
        let mut c = LogoCache::default();
        let pm = c.get(&LogoSource::default(), 160, &mut t).expect("logo renders");
        // Center of the cloud is blue and opaque
        let p = pm.pixel(10, 85).unwrap();
        assert!(p.alpha() > 200 && p.blue() > p.red(), "{p:?}");
        // Corner is transparent
        assert_eq!(pm.pixel(0, 0).unwrap().alpha(), 0);
    }

    #[test]
    fn bad_inputs_dont_panic() {
        let mut t = TextEngine::new(FontLibrary::bundled_only());
        let mut c = LogoCache::default();
        assert!(c.get(&LogoSource::Svg { name: "x".into(), data: "<not svg".into() }, 100, &mut t).is_none());
        assert!(c.get(&LogoSource::Image { name: "x".into(), base64: "!!!".into() }, 100, &mut t).is_none());
        assert!(c.get(&LogoSource::Image { name: "x".into(), base64: "aGVsbG8=".into() }, 100, &mut t).is_none());
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 10"><rect width="20" height="10" fill="red"/></svg>"#;
        let pm = c.get(&LogoSource::Svg { name: "x".into(), data: svg.into() }, 100, &mut t).unwrap();
        assert_eq!(pm.pixel(50, 50).unwrap().red(), 255);
        assert_eq!(pm.pixel(50, 5).unwrap().alpha(), 0, "letterboxed");
    }
}
