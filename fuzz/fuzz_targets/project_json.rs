#![no_main]
//! Any bytes given to the project loader must either fail cleanly or load a
//! project that evaluates without panicking.
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        if let Ok(p) = ntg_core::Project::from_json(s) {
            for t in [0.0, 0.5, 10.0, 1e6] {
                let _ = ntg_core::timing::evaluate(&p, t);
            }
        }
    }
});
