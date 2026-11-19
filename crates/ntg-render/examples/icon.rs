//! Writes the built-in badge as a square PNG. Usage: icon <out.png> <px>
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let px: u32 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let mut text = ntg_render::text::TextEngine::new(ntg_fonts::FontLibrary::bundled_only());
    let mut cache = ntg_render::logo::LogoCache::default();
    let pm = cache.get(&ntg_core::model::LogoSource::default(), px, &mut text).expect("logo");
    pm.save_png(&a[0]).unwrap();
}
