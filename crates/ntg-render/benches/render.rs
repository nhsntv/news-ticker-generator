use criterion::{Criterion, criterion_group, criterion_main};
use ntg_core::presets;
use ntg_render::{FrameOptions, Renderer};

fn bench(c: &mut Criterion) {
    let mut r = Renderer::new(ntg_fonts::FontLibrary::bundled_only());
    let p = presets::ntv_project();
    let mut g = c.benchmark_group("frame");
    g.sample_size(20);
    for (name, w, h) in [("720p", 1280, 720), ("1080p", 1920, 1080), ("4k", 3840, 2160)] {
        let opts = FrameOptions::export(w, h, None);
        // Warm caches
        r.render(&p, 5.0, &opts);
        let mut t = 5.0;
        g.bench_function(name, |b| {
            b.iter(|| {
                t += 1.0 / 30.0;
                r.render(&p, t, &opts)
            })
        });
    }
    g.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
