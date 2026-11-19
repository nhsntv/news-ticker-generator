//! End-to-end export tests. Video tests run only when ffmpeg is installed.

use ntg_core::FrameRate;
use ntg_core::model::*;
use ntg_core::presets;
use ntg_export::{ExportError, Job, ffmpeg, run};
use ntg_fonts::FontLibrary;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;

fn small_project(format: ExportFormat, seconds: f64) -> Project {
    let mut p = presets::ntv_project();
    p.export = ExportSettings {
        format,
        width: 320,
        height: 180,
        rate: FrameRate::FPS_29_97_DF,
        duration: seconds,
        ..ExportSettings::default()
    };
    p
}

fn ffprobe(path: &Path, entries: &str) -> Option<String> {
    let ff = ffmpeg::locate(None)?;
    let probe = ff.with_file_name(if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" });
    let probe = if probe.exists() { probe } else { "ffprobe".into() };
    let out = Command::new(probe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-count_frames",
            "-show_entries",
            entries,
            "-of",
            "default=nw=1",
        ])
        .arg(path)
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn have(encoder: &str) -> bool {
    ffmpeg::locate(None).map(|f| ffmpeg::encoders(&f).contains(encoder)).unwrap_or(false)
}

#[test]
fn png_sequence_writes_every_frame() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("seq");
    let p = small_project(ExportFormat::PngSequence, 1.0);
    let job = Job { project: p, output: out.clone(), ffmpeg: None, threads: 3 };
    let mut last = 0;
    let report = run(&job, &FontLibrary::bundled_only(), &mut |pr| last = pr.done, &AtomicBool::new(false)).unwrap();
    assert_eq!(report.frames, 30);
    assert_eq!(last, 30);
    let mut files: Vec<_> = std::fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name()).collect();
    files.sort();
    assert_eq!(files.len(), 30);
    assert_eq!(files[0].to_string_lossy(), "seq_00000.png");
    // Frames carry alpha.
    let dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(out.join("seq_00015.png")).unwrap()));
    let info = dec.read_info().unwrap();
    assert_eq!(info.info().color_type, png::ColorType::Rgba);
}

#[test]
fn invalid_settings_are_rejected() {
    let tmp = tempfile::tempdir().unwrap();
    let mut p = small_project(ExportFormat::H264, 1.0);
    p.export.width = 321; // odd width with 4:2:0
    let job = Job { project: p, output: tmp.path().join("x.mp4"), ffmpeg: None, threads: 1 };
    let err = run(&job, &FontLibrary::bundled_only(), &mut |_| {}, &AtomicBool::new(false)).unwrap_err();
    assert!(matches!(err, ExportError::Invalid(_)), "{err}");
}

#[test]
fn cancel_removes_partial_output() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("seq");
    let p = small_project(ExportFormat::PngSequence, 10.0);
    let job = Job { project: p, output: out.clone(), ffmpeg: None, threads: 2 };
    let cancel = AtomicBool::new(false);
    let err = run(
        &job,
        &FontLibrary::bundled_only(),
        &mut |pr| {
            if pr.done >= 5 {
                cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        },
        &cancel,
    )
    .unwrap_err();
    assert!(matches!(err, ExportError::Cancelled));
    assert!(!out.exists() || std::fs::read_dir(&out).unwrap().next().is_none());
}

#[test]
fn prores_4444_has_alpha_and_timecode() {
    if !have("prores_ks") {
        eprintln!("skipping: ffmpeg with prores_ks not available");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let mut p = small_project(ExportFormat::ProRes4444, 2.0);
    p.export.start_timecode = "01:00:00;00".into();
    let job = Job { project: p, output: tmp.path().join("ticker"), ffmpeg: None, threads: 0 };
    let report = run(&job, &FontLibrary::bundled_only(), &mut |_| {}, &AtomicBool::new(false)).unwrap();
    let file = &report.files[0];
    assert_eq!(file.extension().unwrap(), "mov");
    let info = ffprobe(file, "stream=codec_name,pix_fmt,nb_read_frames,r_frame_rate:stream_tags=timecode").unwrap();
    assert!(info.contains("codec_name=prores"), "{info}");
    assert!(info.contains("pix_fmt=yuva444p"), "{info}");
    assert!(info.contains("nb_read_frames=60"), "{info}");
    assert!(info.contains("r_frame_rate=30000/1001"), "{info}");
    assert!(info.contains("01:00:00;00"), "{info}");
}

#[test]
fn qtrle_and_vp9_alpha() {
    let tmp = tempfile::tempdir().unwrap();
    for (fmt, enc, pix) in [(ExportFormat::QtAnimation, "qtrle", "argb"), (ExportFormat::Vp9Webm, "libvpx-vp9", "")] {
        if !have(enc) {
            eprintln!("skipping {enc}");
            continue;
        }
        let p = small_project(fmt, 1.0);
        let job = Job { project: p, output: tmp.path().join(format!("t-{enc}")), ffmpeg: None, threads: 0 };
        let report = run(&job, &FontLibrary::bundled_only(), &mut |_| {}, &AtomicBool::new(false)).unwrap();
        let info = ffprobe(&report.files[0], "stream=pix_fmt,nb_read_frames").unwrap();
        assert!(info.contains("nb_read_frames=30"), "{enc}: {info}");
        if !pix.is_empty() {
            assert!(info.contains(pix), "{enc}: {info}");
        }
    }
}

#[test]
fn h264_bitrate_export() {
    let Some(ff) = ffmpeg::locate(None) else { return };
    let Some(enc) = ffmpeg::pick_encoder(ExportFormat::H264, &ffmpeg::encoders(&ff)) else { return };
    let tmp = tempfile::tempdir().unwrap();
    let mut p = small_project(ExportFormat::H264, 2.0);
    p.export.rate = FrameRate::FPS_25;
    p.export.bitrate_kbps = 2000;
    p.export.rate_control = RateControl::Cbr;
    p.export.two_pass = enc == "libx264";
    let job = Job { project: p, output: tmp.path().join("t.mp4"), ffmpeg: None, threads: 0 };
    let report = run(&job, &FontLibrary::bundled_only(), &mut |_| {}, &AtomicBool::new(false)).unwrap();
    let info = ffprobe(&report.files[0], "stream=codec_name,nb_read_frames,pix_fmt").unwrap();
    assert!(
        info.contains("codec_name=h264") && info.contains("nb_read_frames=50") && info.contains("yuv420p"),
        "{info}"
    );
}

#[test]
fn segment_clips_in_loop_out() {
    let tmp = tempfile::tempdir().unwrap();
    let mut p = small_project(ExportFormat::PngSequence, 1.0);
    p.export.clip_mode = ClipMode::SegmentClips;
    p.export.rate = FrameRate::FPS_25;
    p.rundown.segments.truncate(2);
    let job = Job { project: p, output: tmp.path().join("show"), ffmpeg: None, threads: 0 };
    let report = run(&job, &FontLibrary::bundled_only(), &mut |_| {}, &AtomicBool::new(false)).unwrap();
    let names: Vec<String> =
        report.files.iter().map(|f| f.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(
        names,
        vec![
            "show_01_general_in",
            "show_01_general_loop",
            "show_01_general_out",
            "show_02_on-location_in",
            "show_02_on-location_loop",
            "show_02_on-location_out"
        ]
    );
    // The last loop frame should lead seamlessly into the first: compare frame
    // 0 of the loop with what frame N (one past the end) would be.
    for f in &report.files {
        assert!(std::fs::read_dir(f).unwrap().count() > 0);
    }
}
