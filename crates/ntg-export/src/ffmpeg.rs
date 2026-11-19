//! Locating ffmpeg and building its command line for each export format.

use ntg_core::model::{ExportFormat, ExportSettings, RateControl};
use ntg_core::timecode;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn exe_name() -> &'static str {
    if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" }
}

/// Finds ffmpeg: an explicit path, `NTG_FFMPEG`, next to the app (or in the
/// macOS bundle's Resources), then `PATH`.
pub fn locate(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit
        && p.is_file()
    {
        return Some(p.to_path_buf());
    }
    if let Some(p) = std::env::var_os("NTG_FFMPEG").map(PathBuf::from)
        && p.is_file()
    {
        return Some(p);
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for cand in
            [dir.join(exe_name()), dir.join("../Resources").join(exe_name()), dir.join("ffmpeg").join(exe_name())]
        {
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(exe_name())).find(|p| p.is_file())
}

/// Encoders this ffmpeg build provides.
pub fn encoders(ffmpeg: &Path) -> BTreeSet<String> {
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-hide_banner", "-encoders"]).stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::null());
    hide_console(&mut cmd);
    let Ok(out) = cmd.output() else { return BTreeSet::new() };
    parse_encoders(&String::from_utf8_lossy(&out.stdout))
}

pub fn parse_encoders(text: &str) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    let mut started = false;
    for line in text.lines() {
        if line.trim_start().starts_with("------") {
            started = true;
            continue;
        }
        if !started {
            continue;
        }
        let mut parts = line.split_whitespace();
        let (Some(flags), Some(name)) = (parts.next(), parts.next()) else { continue };
        if flags.starts_with('V') {
            set.insert(name.to_string());
        }
    }
    set
}

/// Candidate encoders in order of preference.
pub fn encoder_candidates(format: ExportFormat) -> &'static [&'static str] {
    match format {
        ExportFormat::ProRes4444 | ExportFormat::ProRes4444Xq => &["prores_ks", "prores_videotoolbox"],
        ExportFormat::QtAnimation => &["qtrle"],
        ExportFormat::PngSequence => &[],
        ExportFormat::Vp9Webm => &["libvpx-vp9"],
        ExportFormat::H264 => {
            &["libx264", "h264_videotoolbox", "h264_mf", "h264_nvenc", "h264_qsv", "h264_amf", "libopenh264"]
        }
        ExportFormat::Hevc => &["libx265", "hevc_videotoolbox", "hevc_mf", "hevc_nvenc", "hevc_qsv", "hevc_amf"],
    }
}

pub fn pick_encoder(format: ExportFormat, available: &BTreeSet<String>) -> Option<&'static str> {
    encoder_candidates(format).iter().copied().find(|e| available.contains(*e))
}

fn null_output() -> &'static str {
    if cfg!(windows) { "NUL" } else { "/dev/null" }
}

/// Builds ffmpeg arguments for raw RGBA frames on stdin.
///
/// `pass` is `Some((n, logfile))` for two-pass encodes.
pub fn args(s: &ExportSettings, encoder: &str, out: &Path, start_frame: u64, pass: Option<(u8, &Path)>) -> Vec<String> {
    let alpha = s.effective_alpha();
    let mut a: Vec<String> = Vec::new();
    let mut push = |items: &[&str]| a.extend(items.iter().map(|x| x.to_string()));
    push(&["-hide_banner", "-loglevel", "error", "-nostdin", "-y"]);
    push(&["-f", "rawvideo", "-pix_fmt", "rgba"]);
    let size = format!("{}x{}", s.width, s.height);
    let rate = s.rate.ffmpeg_rate();
    push(&["-s", &size, "-framerate", &rate, "-i", "-"]);
    push(&["-an"]);

    let kbps = s.bitrate_kbps.max(1);
    let max_kbps = s.max_bitrate_kbps.max(kbps);
    let b = format!("{kbps}k");
    let maxr = format!("{max_kbps}k");
    let buf = format!("{}k", max_kbps * 2);
    let q = s.quality.to_string();

    // RGB → YUV with BT.709 (ffmpeg's implicit default is BT.601).
    let yuv = |pix: &str| format!("scale=out_color_matrix=bt709:out_range=tv,format={pix}");
    let tag709 = ["-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709"];

    match s.format {
        ExportFormat::ProRes4444 | ExportFormat::ProRes4444Xq => {
            let pix = if alpha { "yuva444p10le" } else { "yuv444p10le" };
            if encoder == "prores_ks" {
                let profile = if s.format == ExportFormat::ProRes4444Xq { "5" } else { "4" };
                push(&["-vf", &yuv(pix), "-c:v", "prores_ks", "-profile:v", profile, "-vendor", "apl0"]);
                if alpha {
                    push(&["-alpha_bits", "16"]);
                }
            } else {
                let profile = if s.format == ExportFormat::ProRes4444Xq { "xq" } else { "4444" };
                push(&["-vf", &yuv(pix), "-c:v", encoder, "-profile:v", profile]);
            }
            push(&tag709);
        }
        ExportFormat::QtAnimation => {
            let pix = if alpha { "argb" } else { "rgb24" };
            push(&["-c:v", "qtrle", "-pix_fmt", pix]);
        }
        ExportFormat::Vp9Webm => {
            let pix = if alpha { "yuva420p" } else { "yuv420p" };
            push(&["-vf", &yuv(pix), "-c:v", "libvpx-vp9", "-row-mt", "1", "-deadline", "good", "-cpu-used", "2"]);
            if alpha {
                push(&["-auto-alt-ref", "0"]);
            }
            match s.rate_control {
                RateControl::Quality => push(&["-crf", &q, "-b:v", "0"]),
                RateControl::Vbr => push(&["-b:v", &b, "-maxrate", &maxr]),
                RateControl::Cbr => push(&["-b:v", &b, "-minrate", &b, "-maxrate", &b]),
            }
            push(&tag709);
        }
        ExportFormat::H264 | ExportFormat::Hevc => {
            push(&["-vf", &yuv("yuv420p"), "-c:v", encoder]);
            let x26x = encoder == "libx264" || encoder == "libx265";
            match (s.rate_control, x26x) {
                (RateControl::Quality, true) => push(&["-crf", &q]),
                (RateControl::Quality, false) => {
                    if encoder.ends_with("videotoolbox") {
                        // 0..51 CRF-style → 100..0 quality
                        let vq = (100 - (s.quality.min(51) as u32 * 100 / 51)).to_string();
                        push(&["-q:v", &vq]);
                    } else {
                        push(&["-b:v", &b]);
                    }
                }
                (RateControl::Vbr, _) => push(&["-b:v", &b, "-maxrate", &maxr, "-bufsize", &buf]),
                (RateControl::Cbr, _) => {
                    push(&["-b:v", &b, "-minrate", &b, "-maxrate", &b, "-bufsize", &buf]);
                    if encoder == "libx264" {
                        push(&["-x264-params", "nal-hrd=cbr"]);
                    }
                }
            }
            if s.format == ExportFormat::Hevc {
                push(&["-tag:v", "hvc1"]);
            }
            push(&tag709);
            push(&["-movflags", "+faststart"]);
        }
        ExportFormat::PngSequence => {}
    }

    if let Some((n, log)) = pass {
        push(&["-pass", &n.to_string(), "-passlogfile", &log.to_string_lossy()]);
    }
    // Start timecode (QuickTime / MP4 write a timecode track).
    if matches!(
        s.format,
        ExportFormat::ProRes4444
            | ExportFormat::ProRes4444Xq
            | ExportFormat::QtAnimation
            | ExportFormat::H264
            | ExportFormat::Hevc
    ) {
        let base = timecode::parse_duration(&s.start_timecode, s.rate).unwrap_or(0);
        let tc = timecode::format_timecode(base + start_frame, s.rate);
        push(&["-timecode", &tc]);
    }
    if matches!(pass, Some((1, _))) {
        push(&["-f", "null", null_output()]);
    } else {
        a.push(out.to_string_lossy().into_owned());
    }
    a
}

/// Prevents a console window from flashing up on Windows.
pub fn hide_console(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = cmd;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_encoder_list() {
        let text = "Encoders:\n V..... = Video\n ------\n V....D libx264              libx264 H.264\n VF.... prores_ks            Apple ProRes\n A....D aac                  AAC\n";
        let e = parse_encoders(text);
        assert!(e.contains("libx264") && e.contains("prores_ks"));
        assert!(!e.contains("aac"));
        assert_eq!(pick_encoder(ExportFormat::H264, &e), Some("libx264"));
        assert_eq!(pick_encoder(ExportFormat::Hevc, &e), None);
    }

    #[test]
    fn prores_alpha_args() {
        let s = ExportSettings::default();
        let a = args(&s, "prores_ks", Path::new("out.mov"), 0, None).join(" ");
        assert!(a.contains("-pix_fmt rgba"));
        assert!(a.contains("format=yuva444p10le"));
        assert!(a.contains("-profile:v 4"));
        assert!(a.contains("-alpha_bits 16"));
        assert!(a.contains("-framerate 30000/1001"));
        assert!(a.contains("-timecode 00:00:00;00"));
        assert!(a.ends_with("out.mov"));
    }

    #[test]
    fn h264_cbr_args() {
        let s = ExportSettings {
            format: ExportFormat::H264,
            rate_control: RateControl::Cbr,
            bitrate_kbps: 8000,
            start_timecode: "01:00:00;00".into(),
            ..Default::default()
        };
        let a = args(&s, "libx264", Path::new("o.mp4"), 30, None).join(" ");
        assert!(a.contains("-b:v 8000k -minrate 8000k -maxrate 8000k"));
        assert!(a.contains("nal-hrd=cbr"));
        assert!(a.contains("format=yuv420p"));
        assert!(a.contains("-timecode 01:00:01;00"));
        let p1 = args(&s, "libx264", Path::new("o.mp4"), 0, Some((1, Path::new("log")))).join(" ");
        assert!(p1.contains("-pass 1") && p1.contains("-f null"));
    }

    #[test]
    fn webm_has_no_timecode() {
        let s =
            ExportSettings { format: ExportFormat::Vp9Webm, rate_control: RateControl::Quality, ..Default::default() };
        let a = args(&s, "libvpx-vp9", Path::new("o.webm"), 0, None).join(" ");
        assert!(!a.contains("-timecode"));
        assert!(a.contains("-crf 20 -b:v 0"));
        assert!(a.contains("yuva420p"));
    }
}
