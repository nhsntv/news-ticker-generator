#![no_main]
use libfuzzer_sys::fuzz_target;
use ntg_core::timecode::{self, FrameRate};

fuzz_target!(|data: &[u8]| {
    let s = String::from_utf8_lossy(data);
    let _ = FrameRate::parse(&s);
    for (_, r) in FrameRate::PRESETS {
        if let Ok(f) = timecode::parse_duration(&s, r) {
            let text = timecode::format_timecode(f, r);
            assert_eq!(timecode::parse_duration(&text, r).unwrap(), f);
        }
    }
});
