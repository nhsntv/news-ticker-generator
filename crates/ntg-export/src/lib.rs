//! Exports projects to video files or PNG sequences.
//!
//! Frames are rendered on several worker threads (each with its own renderer)
//! and streamed in order to ffmpeg's stdin, so memory use doesn't grow with
//! the length of the export.

pub mod ffmpeg;

use ntg_core::loops;
use ntg_core::model::*;
use ntg_fonts::FontLibrary;
use ntg_render::{FrameOptions, Renderer};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("{0}")]
    Invalid(String),
    #[error(
        "ffmpeg wasn't found. PNG sequences work without it; for video, install ffmpeg or set its location in Settings."
    )]
    NoFfmpeg,
    #[error("this ffmpeg can't encode {0}. Try a different format, or point Settings at a fuller ffmpeg build.")]
    NoEncoder(String),
    #[error("ffmpeg stopped with an error: {0}")]
    Ffmpeg(String),
    #[error("couldn't write {path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("export cancelled")]
    Cancelled,
}

fn io_err(path: &Path) -> impl FnOnce(std::io::Error) -> ExportError + '_ {
    move |source| ExportError::Io { path: path.to_path_buf(), source }
}

#[derive(Clone, Debug, Default)]
pub struct Progress {
    /// Frames finished across the whole job.
    pub done: u64,
    pub total: u64,
    pub file: String,
    pub elapsed: Duration,
}

impl Progress {
    pub fn fraction(&self) -> f32 {
        if self.total == 0 { 0.0 } else { (self.done as f64 / self.total as f64) as f32 }
    }
    pub fn eta(&self) -> Option<Duration> {
        if self.done == 0 || self.done >= self.total {
            return None;
        }
        let per = self.elapsed.as_secs_f64() / self.done as f64;
        Some(Duration::from_secs_f64(per * (self.total - self.done) as f64))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub files: Vec<PathBuf>,
    pub frames: u64,
    pub notes: Vec<String>,
    pub encoder: Option<String>,
    pub elapsed: Duration,
}

pub struct Job {
    pub project: Project,
    /// File path (or folder for PNG sequences). Extension is added if missing.
    pub output: PathBuf,
    pub ffmpeg: Option<PathBuf>,
    /// 0 = automatic.
    pub threads: usize,
}

/// One file to produce: a frame range of a (possibly modified) project.
struct Piece {
    project: Project,
    start_frame: u64,
    frames: u64,
    path: PathBuf,
    label: String,
}

fn with_ext(p: &Path, ext: &str) -> PathBuf {
    if p.extension().map(|e| e.eq_ignore_ascii_case(ext)).unwrap_or(false) {
        p.to_path_buf()
    } else {
        p.with_extension(ext)
    }
}

fn stem_of(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "ticker".into())
}

fn safe(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

/// Works out every file the job will write.
fn plan_pieces(job: &Job, renderer: &mut Renderer) -> Result<(Vec<Piece>, Vec<String>), ExportError> {
    let s = &job.project.export;
    let rate = s.rate;
    let ext = s.format.extension();
    let mut notes = Vec::new();
    match s.clip_mode {
        ClipMode::Full => {
            let (start, frames) = match s.range {
                Some((a, b)) => {
                    let sf = rate.seconds_to_frames(a);
                    (sf, rate.seconds_to_frames(b).saturating_sub(sf))
                }
                None => (0, s.frame_count()),
            };
            if frames == 0 {
                return Err(ExportError::Invalid("Nothing to export: the range is shorter than one frame.".into()));
            }
            let path =
                if s.format == ExportFormat::PngSequence { job.output.clone() } else { with_ext(&job.output, ext) };
            Ok((
                vec![Piece {
                    project: job.project.clone(),
                    start_frame: start,
                    frames,
                    path,
                    label: stem_of(&job.output),
                }],
                notes,
            ))
        }
        ClipMode::SegmentClips => {
            let mut pieces = Vec::new();
            let dir = if s.format == ExportFormat::PngSequence {
                job.output.clone()
            } else {
                job.output.parent().map(Path::to_path_buf).unwrap_or_default()
            };
            let stem = stem_of(&job.output);
            for (i, seg) in job.project.rundown.segments.iter().enumerate() {
                let Some(ci) = job.project.config_index(&seg.config) else { continue };
                let mut theme = job.project.theme.clone();
                let mut cfg = job.project.configs[ci].clone();
                let crawl_px = (cfg.crawl.show).then(|| renderer.crawl_pass_width(&theme, &cfg)).filter(|w| *w > 0.0);
                let plan = loops::plan(&theme, &cfg, rate, crawl_px, 4.0, 600.0);
                loops::apply(&plan, &mut theme, &mut cfg);
                for n in &plan.notes {
                    notes.push(format!("{} ({}): {n}", cfg.name, i + 1));
                }
                let mut p = job.project.clone();
                p.theme = theme;
                p.configs[ci] = cfg.clone();
                let total = plan.intro_frames + plan.loop_frames;
                p.rundown = Rundown {
                    segments: vec![Segment {
                        config: seg.config.clone(),
                        duration: rate.frames_to_seconds(total),
                        note: String::new(),
                    }],
                    intro: true,
                    outro: true,
                };
                let base = format!("{stem}_{:02}_{}", i + 1, safe(&cfg.id));
                let name = |part: &str| {
                    let f = format!("{base}_{part}");
                    if s.format == ExportFormat::PngSequence { dir.join(f) } else { dir.join(format!("{f}.{ext}")) }
                };
                pieces.push(Piece {
                    project: p.clone(),
                    start_frame: 0,
                    frames: plan.intro_frames,
                    path: name("in"),
                    label: format!("{base} in"),
                });
                pieces.push(Piece {
                    project: p.clone(),
                    start_frame: plan.intro_frames,
                    frames: plan.loop_frames,
                    path: name("loop"),
                    label: format!("{base} loop"),
                });
                pieces.push(Piece {
                    project: p,
                    start_frame: total,
                    frames: plan.outro_frames,
                    path: name("out"),
                    label: format!("{base} out"),
                });
            }
            if pieces.is_empty() {
                return Err(ExportError::Invalid("The rundown has no segments to export.".into()));
            }
            Ok((pieces, notes))
        }
    }
}

/// Runs an export. `fonts` is cloned per worker thread.
pub fn run(
    job: &Job,
    fonts: &FontLibrary,
    progress: &mut dyn FnMut(&Progress),
    cancel: &AtomicBool,
) -> Result<Report, ExportError> {
    let s = &job.project.export;
    let problems = s.validate();
    if !problems.is_empty() {
        return Err(ExportError::Invalid(problems.join(" ")));
    }
    let started = Instant::now();
    let mut planner = Renderer::new(fonts.fork());
    let (pieces, notes) = plan_pieces(job, &mut planner)?;
    drop(planner);

    let mut encoder = None;
    let ff = if s.format.needs_ffmpeg() {
        let ff = ffmpeg::locate(job.ffmpeg.as_deref()).ok_or(ExportError::NoFfmpeg)?;
        let enc = ffmpeg::pick_encoder(s.format, &ffmpeg::encoders(&ff))
            .ok_or_else(|| ExportError::NoEncoder(s.format.label().into()))?;
        encoder = Some(enc.to_string());
        Some(ff)
    } else {
        None
    };
    let two_pass = s.two_pass
        && s.rate_control != RateControl::Quality
        && matches!(encoder.as_deref(), Some("libx264" | "libx265" | "libvpx-vp9"));
    let passes: u64 = if two_pass { 2 } else { 1 };
    let total: u64 = pieces.iter().map(|p| p.frames).sum::<u64>() * passes;
    let mut done = 0u64;
    let mut report = Report { notes, encoder: encoder.clone(), ..Default::default() };

    for piece in &pieces {
        if let Some(parent) = piece.path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(io_err(parent))?;
        }
        let log = std::env::temp_dir().join(format!("ntg-2pass-{}-{}", std::process::id(), safe(&piece.label)));
        for pass in 1..=passes {
            let pass_arg = two_pass.then_some((pass as u8, log.as_path()));
            let mut sink: Box<dyn Sink> = match (&ff, s.format) {
                (_, ExportFormat::PngSequence) => Box::new(PngSink::new(&piece.path, piece.frames)?),
                (Some(ff), _) => Box::new(FfmpegSink::spawn(
                    ff,
                    s,
                    encoder.as_deref().unwrap(),
                    &piece.path,
                    piece.start_frame,
                    pass_arg,
                )?),
                (None, _) => return Err(ExportError::NoFfmpeg),
            };
            let result = render_piece(job, fonts, piece, sink.as_mut(), cancel, &mut |n| {
                progress(&Progress { done: done + n, total, file: piece.label.clone(), elapsed: started.elapsed() });
            });
            match result {
                Ok(()) => sink.finish()?,
                Err(e) => {
                    sink.abort();
                    return Err(e);
                }
            }
            done += piece.frames;
        }
        if two_pass {
            for suffix in ["-0.log", "-0.log.mbtree", "-0.log.temp", "-0.log.mbtree.temp"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", log.display()));
            }
        }
        report.files.push(piece.path.clone());
        report.frames += piece.frames;
    }
    report.elapsed = started.elapsed();
    if !report.notes.is_empty()
        && s.clip_mode == ClipMode::SegmentClips
        && let Some(first) = report.files.first()
    {
        let txt = first.parent().unwrap_or(Path::new(".")).join(format!("{}_notes.txt", stem_of(&job.output)));
        let _ = std::fs::write(txt, report.notes.join("\n") + "\n");
    }
    Ok(report)
}

fn worker_count(job: &Job) -> usize {
    let s = &job.project.export;
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2);
    let frame_bytes = s.width as usize * s.height as usize * 4;
    // Each worker holds about three frames; keep the total under ~1.5 GB.
    let by_memory = (1_500_000_000 / (frame_bytes * 3).max(1)).max(1);
    let wanted = if job.threads == 0 { cores.min(8) } else { job.threads };
    wanted.clamp(1, 32).min(by_memory)
}

enum Payload {
    Raw(Vec<u8>),
    Png(Vec<u8>),
}

fn render_piece(
    job: &Job,
    fonts: &FontLibrary,
    piece: &Piece,
    sink: &mut dyn Sink,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<(), ExportError> {
    let s = &job.project.export;
    let workers = worker_count(job).min(piece.frames.max(1) as usize);
    let rate = s.rate;
    let bg = (!s.effective_alpha()).then_some(s.background.with_alpha_mul(1.0)).map(|mut c| {
        c.a = 255;
        c
    });
    let opts = FrameOptions::export(s.width, s.height, bg);
    let wants_png = sink.wants_png();
    let stop = Arc::new(AtomicBool::new(false));
    let project = Arc::new(piece.project.clone());
    let placement = Arc::new(ntg_core::timing::placement(&project));

    std::thread::scope(|scope| -> Result<(), ExportError> {
        let mut rxs = Vec::with_capacity(workers);
        for w in 0..workers {
            let (tx, rx) = mpsc::sync_channel::<Result<Payload, String>>(1);
            rxs.push(rx);
            let fonts = fonts.fork();
            let opts = opts.clone();
            let stop = stop.clone();
            let project = project.clone();
            let placement = placement.clone();
            let first = piece.start_frame;
            let count = piece.frames;
            scope.spawn(move || {
                let mut r = Renderer::new(fonts);
                let mut pm = ntg_render::tiny_skia::Pixmap::new(opts.width, opts.height).expect("frame size");
                let mut buf = Vec::new();
                let mut i = w as u64;
                while i < count {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let t = rate.frames_to_seconds(first + i);
                    let scene = ntg_core::timing::evaluate_with(&project, &placement, t);
                    r.render_into(&project, &scene, &opts, &mut pm);
                    ntg_render::to_straight_rgba_into(&pm, &mut buf);
                    let payload = if wants_png {
                        match encode_png(&buf, opts.width, opts.height) {
                            Ok(b) => Ok(Payload::Png(b)),
                            Err(e) => Err(e),
                        }
                    } else {
                        Ok(Payload::Raw(std::mem::take(&mut buf)))
                    };
                    if tx.send(payload).is_err() {
                        return;
                    }
                    i += workers as u64;
                }
            });
        }
        let result = (|| {
            for i in 0..piece.frames {
                if cancel.load(Ordering::Relaxed) {
                    return Err(ExportError::Cancelled);
                }
                let rx = &rxs[(i % workers as u64) as usize];
                let payload =
                    rx.recv().map_err(|_| ExportError::Ffmpeg("a render thread stopped unexpectedly".into()))?;
                match payload.map_err(ExportError::Ffmpeg)? {
                    Payload::Raw(b) => sink.write_raw(i, &b)?,
                    Payload::Png(b) => sink.write_png(i, &b)?,
                }
                progress(i + 1);
            }
            Ok(())
        })();
        stop.store(true, Ordering::Relaxed);
        drop(rxs);
        result
    })
}

fn encode_png(rgba: &[u8], w: u32, h: u32) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(rgba.len() / 4);
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

trait Sink {
    fn wants_png(&self) -> bool {
        false
    }
    fn write_raw(&mut self, _index: u64, _rgba: &[u8]) -> Result<(), ExportError> {
        unreachable!("sink takes PNG frames")
    }
    fn write_png(&mut self, _index: u64, _png: &[u8]) -> Result<(), ExportError> {
        unreachable!("sink takes raw frames")
    }
    fn finish(self: Box<Self>) -> Result<(), ExportError>;
    fn abort(self: Box<Self>);
}

struct PngSink {
    dir: PathBuf,
    stem: String,
    digits: usize,
    written: Vec<PathBuf>,
}

impl PngSink {
    fn new(dir: &Path, frames: u64) -> Result<Self, ExportError> {
        std::fs::create_dir_all(dir).map_err(io_err(dir))?;
        let digits = frames.max(1).to_string().len().max(5);
        Ok(Self { dir: dir.to_path_buf(), stem: stem_of(dir), digits, written: Vec::new() })
    }
}

impl Sink for PngSink {
    fn wants_png(&self) -> bool {
        true
    }
    fn write_png(&mut self, index: u64, png: &[u8]) -> Result<(), ExportError> {
        let p = self.dir.join(format!("{}_{:0width$}.png", self.stem, index, width = self.digits));
        std::fs::write(&p, png).map_err(io_err(&p))?;
        self.written.push(p);
        Ok(())
    }
    fn finish(self: Box<Self>) -> Result<(), ExportError> {
        Ok(())
    }
    fn abort(self: Box<Self>) {
        for p in &self.written {
            let _ = std::fs::remove_file(p);
        }
        let _ = std::fs::remove_dir(&self.dir);
    }
}

struct FfmpegSink {
    child: Child,
    stdin: Option<std::process::ChildStdin>,
    stderr: Option<std::thread::JoinHandle<String>>,
    path: PathBuf,
    writes_file: bool,
}

impl FfmpegSink {
    fn spawn(
        ff: &Path,
        s: &ExportSettings,
        encoder: &str,
        out: &Path,
        start_frame: u64,
        pass: Option<(u8, &Path)>,
    ) -> Result<Self, ExportError> {
        let args = ffmpeg::args(s, encoder, out, start_frame, pass);
        log::info!("ffmpeg {}", args.join(" "));
        let mut cmd = Command::new(ff);
        cmd.args(&args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
        ffmpeg::hide_console(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| ExportError::Ffmpeg(format!("couldn't start ffmpeg: {e}")))?;
        let stdin = child.stdin.take();
        let mut err = child.stderr.take();
        let stderr = std::thread::spawn(move || {
            let mut s = String::new();
            if let Some(e) = err.as_mut() {
                let _ = e.read_to_string(&mut s);
            }
            s
        });
        Ok(Self {
            child,
            stdin,
            stderr: Some(stderr),
            path: out.to_path_buf(),
            writes_file: !matches!(pass, Some((1, _))),
        })
    }

    fn stderr_tail(&mut self) -> String {
        let text = self.stderr.take().and_then(|h| h.join().ok()).unwrap_or_default();
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        let tail = lines[lines.len().saturating_sub(4)..].join(" / ");
        if tail.is_empty() { "no details".into() } else { tail }
    }
}

impl Sink for FfmpegSink {
    fn write_raw(&mut self, _index: u64, rgba: &[u8]) -> Result<(), ExportError> {
        let Some(stdin) = self.stdin.as_mut() else { return Err(ExportError::Ffmpeg("ffmpeg input closed".into())) };
        if stdin.write_all(rgba).is_err() {
            self.stdin = None;
            let _ = self.child.wait();
            let tail = self.stderr_tail();
            return Err(ExportError::Ffmpeg(tail));
        }
        Ok(())
    }
    fn finish(mut self: Box<Self>) -> Result<(), ExportError> {
        drop(self.stdin.take());
        let status = self.child.wait().map_err(|e| ExportError::Ffmpeg(e.to_string()))?;
        if !status.success() {
            let tail = self.stderr_tail();
            if self.writes_file {
                let _ = std::fs::remove_file(&self.path);
            }
            return Err(ExportError::Ffmpeg(tail));
        }
        let _ = self.stderr_tail();
        Ok(())
    }
    fn abort(mut self: Box<Self>) {
        drop(self.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = self.stderr_tail();
        if self.writes_file {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Renders a single frame to a PNG file (straight alpha).
pub fn still(project: &Project, fonts: FontLibrary, t: f64, path: &Path) -> Result<(), ExportError> {
    let s = &project.export;
    let bg = (!s.effective_alpha()).then(|| {
        let mut c = s.background;
        c.a = 255;
        c
    });
    let mut r = Renderer::new(fonts);
    let pm = r.render(project, t, &FrameOptions::export(s.width, s.height, bg));
    let rgba = ntg_render::to_straight_rgba(&pm);
    let bytes = encode_png(&rgba, pm.width(), pm.height()).map_err(ExportError::Ffmpeg)?;
    std::fs::write(path, bytes).map_err(io_err(path))
}
