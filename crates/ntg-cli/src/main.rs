//! `ntg`: render ticker projects from the command line.

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use ntg_core::model::*;
use ntg_core::timecode::{self, FrameRate};
use ntg_fonts::{FontLibrary, Options};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Parser)]
#[command(name = "ntg", version, about = "Render News Ticker Generator projects")]
struct Cli {
    /// Only use the built-in fonts (identical output on every machine).
    #[arg(long, global = true)]
    no_system_fonts: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Copy, Clone, ValueEnum)]
enum Format {
    Prores,
    ProresXq,
    Qtrle,
    Png,
    Vp9,
    H264,
    Hevc,
}

impl From<Format> for ExportFormat {
    fn from(f: Format) -> Self {
        match f {
            Format::Prores => ExportFormat::ProRes4444,
            Format::ProresXq => ExportFormat::ProRes4444Xq,
            Format::Qtrle => ExportFormat::QtAnimation,
            Format::Png => ExportFormat::PngSequence,
            Format::Vp9 => ExportFormat::Vp9Webm,
            Format::H264 => ExportFormat::H264,
            Format::Hevc => ExportFormat::Hevc,
        }
    }
}

#[derive(Copy, Clone, ValueEnum)]
enum Rc {
    Vbr,
    Cbr,
    Quality,
}

#[derive(Subcommand)]
enum Cmd {
    /// Write a starter project with the NTV theme and all configurations.
    New { path: PathBuf },
    /// Show configurations, rundown and export settings.
    Info { project: PathBuf },
    /// Render a video file or PNG sequence.
    Render {
        project: PathBuf,
        /// Output file (or folder for PNG sequences).
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, value_enum)]
        format: Option<Format>,
        /// WIDTHxHEIGHT, e.g. 3840x2160
        #[arg(long)]
        size: Option<String>,
        /// 23.976, 24, 25, 29.97, 29.97df, 30, 50, 59.94df, 60, or N/D
        #[arg(long)]
        fps: Option<String>,
        /// hh:mm:ss:ff, hh:mm:ss, hh:mm, or e.g. 90s
        #[arg(long)]
        duration: Option<String>,
        /// Bitrate, e.g. 20000k or 20M
        #[arg(long)]
        bitrate: Option<String>,
        #[arg(long, value_enum)]
        rate_control: Option<Rc>,
        /// CRF/CQ value for constant-quality encodes
        #[arg(long)]
        quality: Option<u8>,
        #[arg(long)]
        two_pass: bool,
        /// Flatten onto the background color instead of keeping alpha.
        #[arg(long)]
        no_alpha: bool,
        /// Background color for --no-alpha, e.g. #000000
        #[arg(long)]
        background: Option<String>,
        /// Export in/loop/out clips for every rundown segment.
        #[arg(long)]
        clips: bool,
        /// Only this range, e.g. 00:00:10:00-00:00:20:00
        #[arg(long)]
        range: Option<String>,
        /// Start timecode written into the file
        #[arg(long)]
        start_tc: Option<String>,
        #[arg(long, default_value_t = 0)]
        threads: usize,
        /// Path to ffmpeg
        #[arg(long)]
        ffmpeg: Option<PathBuf>,
    },
    /// Render a single frame to PNG.
    Still {
        project: PathBuf,
        /// Time (hh:mm:ss:ff, seconds, ...)
        #[arg(long, default_value = "5s")]
        at: String,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long)]
        size: Option<String>,
    },
    /// Search Google Fonts or download a family into the font cache.
    Fonts {
        #[arg(long)]
        search: Option<String>,
        #[arg(long)]
        download: Option<String>,
    },
}

fn load(path: &PathBuf) -> Result<Project> {
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(Project::from_json(&text)?)
}

fn parse_size(s: &str) -> Result<(u32, u32)> {
    let (w, h) = s
        .to_ascii_lowercase()
        .split_once('x')
        .map(|(a, b)| (a.trim().to_string(), b.trim().to_string()))
        .context("size must look like 1920x1080")?;
    Ok((w.parse()?, h.parse()?))
}

fn parse_bitrate(s: &str) -> Result<u32> {
    let l = s.trim().to_ascii_lowercase();
    let (num, mult) = if let Some(n) = l.strip_suffix('m') {
        (n, 1000.0)
    } else if let Some(n) = l.strip_suffix('k') {
        (n, 1.0)
    } else {
        (l.as_str(), 0.001)
    };
    let v: f64 = num.trim().parse().context("bitrate must look like 20M or 8000k")?;
    if !v.is_finite() || v <= 0.0 {
        bail!("bitrate must be above zero");
    }
    Ok((v * mult).round().max(1.0) as u32)
}

fn fonts(no_system: bool) -> FontLibrary {
    if no_system { FontLibrary::bundled_only() } else { FontLibrary::new(Options::default()) }
}

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::New { path } => {
            let p = ntg_core::presets::ntv_project();
            std::fs::write(&path, p.to_json()).with_context(|| format!("writing {}", path.display()))?;
            println!("Wrote {}", path.display());
        }
        Cmd::Info { project } => {
            let p = load(&project)?;
            let e = &p.export;
            println!("{}", p.name);
            println!(
                "  {}×{} at {}, {} ({} frames)",
                e.width,
                e.height,
                e.rate,
                timecode::format_timecode(e.frame_count(), e.rate),
                e.frame_count()
            );
            println!("  format: {}{}", e.format.label(), if e.effective_alpha() { ", alpha" } else { "" });
            println!("Configurations:");
            for c in &p.configs {
                println!("  {:<16} {:<28} {}", c.id, c.name, c.mode.label());
            }
            println!("Rundown:");
            let mut at = 0.0;
            for s in &p.rundown.segments {
                let f = e.rate.seconds_to_frames(at);
                println!(
                    "  {}  {:<16} {}",
                    timecode::format_timecode(f, e.rate),
                    s.config,
                    timecode::format_timecode(e.rate.seconds_to_frames(s.duration), e.rate)
                );
                at += s.duration;
            }
        }
        Cmd::Still { project, at, output, size } => {
            let mut p = load(&project)?;
            if let Some(s) = size {
                (p.export.width, p.export.height) = parse_size(&s)?;
            }
            let frames = timecode::parse_duration(&at, p.export.rate)?;
            let t = p.export.rate.frames_to_seconds(frames);
            ntg_export::still(&p, fonts(cli.no_system_fonts), t, &output)?;
            println!("Wrote {}", output.display());
        }
        Cmd::Fonts { search, download } => {
            if let Some(q) = search {
                for e in ntg_fonts::google::catalog().search(&q, 30) {
                    let w: Vec<String> =
                        e.styles.iter().map(|(w, i)| format!("{w}{}", if *i { "i" } else { "" })).collect();
                    println!("{:<32} {:<12} {}", e.family, e.category, w.join(" "));
                }
            }
            if let Some(f) = download {
                let mut lib = fonts(false);
                let n = lib.download_google(&f, &[])?;
                println!(
                    "Downloaded {n} styles of {f} to {}",
                    lib.cache_dir().map(|d| d.display().to_string()).unwrap_or_default()
                );
            }
        }
        Cmd::Render {
            project,
            output,
            format,
            size,
            fps,
            duration,
            bitrate,
            rate_control,
            quality,
            two_pass,
            no_alpha,
            background,
            clips,
            range,
            start_tc,
            threads,
            ffmpeg,
        } => {
            let mut p = load(&project)?;
            let e = &mut p.export;
            if let Some(f) = format {
                e.format = f.into();
            }
            if let Some(s) = size {
                (e.width, e.height) = parse_size(&s)?;
            }
            if let Some(f) = fps {
                e.rate = FrameRate::parse(&f)?;
                if e.rate.supports_drop_frame() && !f.to_ascii_lowercase().contains("df") {
                    e.rate.drop_frame = false;
                }
            }
            if let Some(d) = duration {
                e.duration = e.rate.frames_to_seconds(timecode::parse_duration(&d, e.rate)?);
            }
            if let Some(b) = bitrate {
                e.bitrate_kbps = parse_bitrate(&b)?;
                e.max_bitrate_kbps = e.max_bitrate_kbps.max(e.bitrate_kbps);
            }
            if let Some(rc) = rate_control {
                e.rate_control = match rc {
                    Rc::Vbr => RateControl::Vbr,
                    Rc::Cbr => RateControl::Cbr,
                    Rc::Quality => RateControl::Quality,
                };
            }
            if let Some(q) = quality {
                e.quality = q;
            }
            e.two_pass |= two_pass;
            if no_alpha {
                e.alpha = false;
            }
            if let Some(bg) = background {
                e.background = bg.parse()?;
            }
            if clips {
                e.clip_mode = ClipMode::SegmentClips;
            }
            if let Some(tc) = start_tc {
                timecode::parse_duration(&tc, e.rate)?;
                e.start_timecode = tc;
            }
            if let Some(r) = range {
                let (a, b) = r.split_once('-').context("range must look like START-END")?;
                let fa = timecode::parse_duration(a, e.rate)?;
                let fb = timecode::parse_duration(b, e.rate)?;
                e.range = Some((e.rate.frames_to_seconds(fa), e.rate.frames_to_seconds(fb)));
            }
            let cancel = Arc::new(AtomicBool::new(false));
            let job = ntg_export::Job { project: p, output, ffmpeg, threads };
            let lib = fonts(cli.no_system_fonts);
            let mut last = std::time::Instant::now();
            let tty = std::io::IsTerminal::is_terminal(&std::io::stderr());
            let mut last_decile = 0;
            let report = ntg_export::run(
                &job,
                &lib,
                &mut |pr| {
                    let eta = pr.eta().map(|d| format!(", {}s left", d.as_secs())).unwrap_or_default();
                    if tty {
                        if last.elapsed().as_millis() > 200 || pr.done == pr.total {
                            last = std::time::Instant::now();
                            eprint!(
                                "\r{:>5.1}%  {}/{} frames  {}{eta}      ",
                                pr.fraction() * 100.0,
                                pr.done,
                                pr.total,
                                pr.file
                            );
                            let _ = std::io::stderr().flush();
                        }
                    } else {
                        let decile = (pr.fraction() * 10.0) as u32;
                        if decile > last_decile {
                            last_decile = decile;
                            eprintln!("{:>3}%  {}/{} frames{eta}", decile * 10, pr.done, pr.total);
                        }
                    }
                },
                &cancel,
            );
            eprintln!();
            let report = report?;
            for n in &report.notes {
                println!("note: {n}");
            }
            for f in &report.files {
                println!("Wrote {}", f.display());
            }
            println!(
                "{} frames in {:.1}s{}",
                report.frames,
                report.elapsed.as_secs_f64(),
                report.encoder.map(|e| format!(" ({e})")).unwrap_or_default()
            );
            let _ = cancel.load(Ordering::Relaxed);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_bitrates() {
        assert_eq!(parse_size("3840x2160").unwrap(), (3840, 2160));
        assert_eq!(parse_size(" 1280 X 720 ").unwrap(), (1280, 720));
        assert!(parse_size("1920").is_err());
        assert_eq!(parse_bitrate("20M").unwrap(), 20_000);
        assert_eq!(parse_bitrate("8000k").unwrap(), 8000);
        assert_eq!(parse_bitrate("2500000").unwrap(), 2500);
        assert!(parse_bitrate("-5M").is_err());
        assert!(parse_bitrate("lots").is_err());
    }
}
