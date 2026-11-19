#![no_main]
//! Arbitrary text in every text box must render without panicking.
use libfuzzer_sys::fuzz_target;
use std::cell::RefCell;

thread_local! {
    static R: RefCell<ntg_render::Renderer> = RefCell::new(ntg_render::Renderer::new(ntg_fonts::FontLibrary::bundled_only()));
}

fuzz_target!(|data: &[u8]| {
    let s = String::from_utf8_lossy(data).into_owned();
    let mut p = ntg_core::presets::ntv_project();
    for c in &mut p.configs {
        c.queue = s.clone();
        c.speakers = s.clone();
        c.tab = s.clone();
        c.location = s.clone();
        c.bug.info = s.clone();
        c.bug.tag = s.clone();
        c.crawl.items = s.clone();
        c.crawl.tag = s.clone();
    }
    R.with(|r| {
        let mut r = r.borrow_mut();
        for t in [0.3, 5.0, 41.0, 75.0] {
            let _ = r.render(&p, t, &ntg_render::FrameOptions::export(320, 180, None));
        }
    });
});
