//! Seamless loop planning for segment clips (in / loop / out).
//!
//! A loop clip is seamless when every repeating motion completes a whole number
//! of cycles inside it: the headline queue, the speaker highlight, the bug info
//! roll, the live dot, the equalizer, and the crawl. Periods are quantized to
//! whole frames, and small adjustments (hold time, info time, crawl speed) are
//! reported back so the user can see what changed.

use crate::model::*;
use crate::timecode::FrameRate;
use crate::timing;

#[derive(Clone, Debug, PartialEq)]
pub struct LoopPlan {
    pub intro_frames: u64,
    pub loop_frames: u64,
    pub outro_frames: u64,
    pub hold_seconds: f32,
    pub info_seconds: f32,
    pub pulse_seconds: f32,
    pub eq_seconds: f32,
    pub speaker_cycle_seconds: f32,
    pub crawl_speed: f32,
    /// False when no loop length within the limit satisfied every motion.
    pub seamless: bool,
    /// Plain-language notes on what was adjusted.
    pub notes: Vec<String>,
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    Header,
    Speakers,
    Info,
    Pulse,
    Eq,
}

#[derive(Clone, Copy, Debug)]
struct Periodic {
    kind: Kind,
    unit: u64,
    count: u64,
}

fn q(seconds: f64, fps: f64) -> u64 {
    ((seconds * fps).round() as u64).max(1)
}

/// Finds a unit length near `target` such that `unit * count` divides `l`.
fn fit_unit(l: u64, target: u64, count: u64, tolerance: f64) -> Option<u64> {
    if count == 0 || !l.is_multiple_of(count) {
        return None;
    }
    let per = l / count; // unit must divide this
    let lo = ((target as f64) * (1.0 - tolerance)).floor().max(1.0) as u64;
    let hi = ((target as f64) * (1.0 + tolerance)).ceil() as u64;
    let mut best: Option<u64> = None;
    for d in 0..=(hi - lo) {
        for cand in [target.saturating_sub(d), target + d] {
            if cand >= lo && cand <= hi && cand > 0 && per.is_multiple_of(cand) {
                match best {
                    Some(b) if b.abs_diff(target) <= cand.abs_diff(target) => {}
                    _ => best = Some(cand),
                }
            }
        }
        if best.is_some() {
            break;
        }
    }
    best
}

/// Plans a seamless loop for one configuration.
///
/// `crawl_pass_px` is the width of one pass of the crawl items (measured by the
/// renderer); pass `None` when the crawl isn't shown.
pub fn plan(
    theme: &Theme,
    cfg: &Configuration,
    rate: FrameRate,
    crawl_pass_px: Option<f64>,
    min_seconds: f64,
    max_seconds: f64,
) -> LoopPlan {
    let fps = rate.fps();
    let m = &theme.motion;
    let enter = m.enter.duration();
    let exit = m.exit.duration();
    let gap = m.gap_seconds as f64;
    let header = timing::header_visible(theme, cfg);
    let mut notes = Vec::new();

    let mut hold = timing::hold_seconds(theme, cfg);
    let mut periodics: Vec<Periodic> = Vec::new();

    if header && m.playback == Playback::Loop {
        let fixed = enter + exit + gap;
        let mut unit = q(fixed + hold, fps);
        let min_unit = (fixed * fps).ceil() as u64;
        if unit < min_unit {
            unit = min_unit.max(1);
        }
        let new_hold = unit as f64 / fps - fixed;
        if (new_hold - hold).abs() > 1e-6 {
            hold = new_hold.max(0.0);
        }
        periodics.push(Periodic { kind: Kind::Header, unit, count: timing::item_count(cfg) as u64 });
    }
    let n_speakers = timing::speaker_count(cfg) as u64;
    let speakers_cycle =
        header && cfg.mode == HeaderMode::Speakers && n_speakers > 1 && cfg.active_speaker == ActiveSpeaker::Cycle;
    if speakers_cycle && m.playback != Playback::Loop {
        periodics.push(Periodic {
            kind: Kind::Speakers,
            unit: q(m.speaker_cycle_seconds as f64, fps),
            count: n_speakers,
        });
    }
    let n_info = timing::info_count(cfg) as u64;
    if cfg.bug.show && n_info > 1 {
        periodics.push(Periodic { kind: Kind::Info, unit: q(theme.bug.info_seconds as f64, fps), count: n_info });
    }
    if cfg.bug.show && cfg.bug.show_tag && cfg.bug.pulse && !cfg.bug.tag.trim().is_empty() {
        periodics.push(Periodic { kind: Kind::Pulse, unit: q(theme.bug.pulse_seconds as f64, fps), count: 1 });
    }
    if header && cfg.mode == HeaderMode::Speakers && theme.header.equalizer {
        periodics.push(Periodic { kind: Kind::Eq, unit: q(m.eq_seconds as f64, fps), count: 1 });
    }

    let min_frames = q(min_seconds.max(0.0), fps);
    let max_frames = q(max_seconds.max(min_seconds), fps).max(min_frames);
    let base = periodics.first().map(|p| p.unit * p.count).unwrap_or(min_frames).max(1);

    let crawl_speed = theme.crawl.speed as f64;
    let crawl_for = |l: u64| -> (f64, f64) {
        match crawl_pass_px {
            Some(w) if w > 0.0 && crawl_speed > 0.0 => {
                let secs = l as f64 / fps;
                let passes = (secs * crawl_speed / w).round().max(1.0);
                let v = passes * w / secs;
                (v, (v - crawl_speed).abs() / crawl_speed)
            }
            _ => (crawl_speed, 0.0),
        }
    };

    // Try multiples of the primary period; keep the first that fits everything,
    // otherwise the one with the fewest misses and smallest crawl change.
    let mut best: Option<(u64, Vec<Option<u64>>, f64, usize)> = None;
    let mut mult = 1u64;
    loop {
        let l = base.saturating_mul(mult);
        if l > max_frames && best.is_some() {
            break;
        }
        if l >= min_frames || l * 2 > max_frames {
            let units: Vec<Option<u64>> = periodics
                .iter()
                .enumerate()
                .map(|(i, p)| if i == 0 { Some(p.unit) } else { fit_unit(l, p.unit, p.count, 0.25) })
                .collect();
            let misses = units.iter().filter(|u| u.is_none()).count();
            let (_, change) = crawl_for(l);
            let crawl_ok = change <= 0.05;
            let score = misses * 2 + usize::from(!crawl_ok);
            let better = match &best {
                None => true,
                Some((_, _, c, s)) => score < *s || (score == *s && change < *c),
            };
            if better {
                best = Some((l, units, change, score));
            }
            if score == 0 {
                break;
            }
        }
        if l > max_frames {
            break;
        }
        mult += 1;
        if mult > 100_000 {
            break;
        }
    }
    let (loop_frames, units, _, score) = best.unwrap_or((base, vec![None; periodics.len()], 0.0, 1));
    let (crawl_v, crawl_change) = crawl_for(loop_frames);

    let mut plan = LoopPlan {
        intro_frames: 0,
        loop_frames,
        outro_frames: 0,
        hold_seconds: hold as f32,
        info_seconds: theme.bug.info_seconds,
        pulse_seconds: theme.bug.pulse_seconds,
        eq_seconds: m.eq_seconds,
        speaker_cycle_seconds: m.speaker_cycle_seconds,
        crawl_speed: crawl_v as f32,
        seamless: score == 0,
        notes: Vec::new(),
    };
    for (p, u) in periodics.iter().zip(&units) {
        let Some(u) = *u else {
            notes.push(format!(
                "Couldn't fit the {} into the loop; expect a small jump at the loop point.",
                kind_name(p.kind)
            ));
            continue;
        };
        let secs = (u as f64 / fps) as f32;
        match p.kind {
            Kind::Header => {
                let orig = timing::hold_seconds(theme, cfg) as f32;
                if (plan.hold_seconds - orig).abs() > 0.0005 {
                    notes.push(format!("Hold time {orig:.3}s → {:.3}s to land on whole frames.", plan.hold_seconds));
                }
            }
            Kind::Speakers => {
                if (secs - m.speaker_cycle_seconds).abs() > 0.0005 {
                    notes.push(format!("Speaker switch time {:.3}s → {secs:.3}s.", m.speaker_cycle_seconds));
                }
                plan.speaker_cycle_seconds = secs;
            }
            Kind::Info => {
                if (secs - theme.bug.info_seconds).abs() > 0.0005 {
                    notes.push(format!("Bug info time {:.3}s → {secs:.3}s.", theme.bug.info_seconds));
                }
                plan.info_seconds = secs;
            }
            Kind::Pulse => plan.pulse_seconds = secs,
            Kind::Eq => plan.eq_seconds = secs,
        }
    }
    if crawl_change > 0.0005 {
        notes.push(format!("Crawl speed {:.1} → {:.1} px/s so each loop ends where it starts.", crawl_speed, crawl_v));
    }
    if crawl_change > 0.05 {
        notes.push("The crawl speed change is larger than 5%; a longer loop would reduce it.".into());
    }

    let fade = m.component_fade_seconds as f64;
    let intro = if header { enter.max(fade) } else { fade };
    plan.intro_frames = (intro * fps).ceil() as u64 + 1;
    plan.outro_frames = ((exit.max(fade) + gap.min(0.25)) * fps).ceil() as u64 + 1;
    plan.notes = notes;
    plan
}

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Header => "headline cycle",
        Kind::Speakers => "speaker highlight",
        Kind::Info => "bug info roll",
        Kind::Pulse => "live dot pulse",
        Kind::Eq => "equalizer",
    }
}

/// Applies a plan's adjusted timings to a theme and configuration.
pub fn apply(plan: &LoopPlan, theme: &mut Theme, cfg: &mut Configuration) {
    cfg.hold_seconds = Some(plan.hold_seconds);
    theme.bug.info_seconds = plan.info_seconds;
    theme.bug.pulse_seconds = plan.pulse_seconds;
    theme.motion.eq_seconds = plan.eq_seconds;
    theme.motion.speaker_cycle_seconds = plan.speaker_cycle_seconds;
    theme.crawl.speed = plan.crawl_speed;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets;
    use crate::timing::{evaluate, info_position, pulse};

    fn setup(id: &str) -> (Project, LoopPlan) {
        let mut p = presets::ntv_project();
        let rate = FrameRate::FPS_29_97;
        let cfg = p.config(id).unwrap().clone();
        let plan = plan(&p.theme, &cfg, rate, Some(5000.0), 5.0, 600.0);
        let ci = p.config_index(id).unwrap();
        let mut theme = p.theme.clone();
        let mut c = cfg;
        apply(&plan, &mut theme, &mut c);
        p.theme = theme;
        p.configs[ci] = c;
        p.rundown = Rundown {
            segments: vec![Segment { config: id.into(), duration: 10_000.0, note: String::new() }],
            intro: true,
            outro: false,
        };
        (p, plan)
    }

    fn assert_periodic(id: &str) {
        let (p, plan) = setup(id);
        let fps = FrameRate::FPS_29_97.fps();
        assert!(plan.seamless, "{id}: {:?}", plan.notes);
        let a0 = plan.intro_frames as f64 / fps;
        let l = plan.loop_frames as f64 / fps;
        for k in 0..40 {
            let t = a0 + k as f64 * 0.731;
            let x = evaluate(&p, t);
            let y = evaluate(&p, t + l);
            assert_eq!(x.headers.len(), y.headers.len(), "{id} t={t}");
            for (hx, hy) in x.headers.iter().zip(&y.headers) {
                assert_eq!(hx.item, hy.item);
                assert!((hx.pose.panel_clip - hy.pose.panel_clip).abs() < 1e-3);
                assert!((hx.pose.text_opacity - hy.pose.text_opacity).abs() < 1e-3);
            }
            for (bx, by) in x.bugs.iter().zip(&y.bugs) {
                assert!((bx.info_pos.rem_euclid(4.0) - by.info_pos.rem_euclid(4.0)).abs() < 1e-3);
                assert!((bx.pulse - by.pulse).abs() < 1e-3);
            }
            let d = (y.crawls[0].distance - x.crawls[0].distance).rem_euclid(5000.0);
            assert!(d < 1e-3 || 5000.0 - d < 1e-3, "{id}: crawl drift {d}");
        }
        let _ = (info_position, pulse);
    }

    #[test]
    fn general_loops() {
        assert_periodic("general");
    }

    #[test]
    fn breaking_loops() {
        assert_periodic("breaking");
    }

    #[test]
    fn desk_loops() {
        assert_periodic("desk");
    }

    #[test]
    fn fit_unit_finds_divisors() {
        assert_eq!(fit_unit(1152, 96, 4, 0.25), Some(96));
        assert_eq!(fit_unit(960, 96, 4, 0.25), Some(80));
        assert_eq!(fit_unit(1200, 96, 4, 0.25), Some(100));
        assert_eq!(fit_unit(1000, 96, 4, 0.25), None);
        assert_eq!(fit_unit(1001, 96, 4, 0.25), None);
    }

    #[test]
    fn nothing_periodic() {
        let p = presets::ntv_project();
        let cfg = p.config("clean-feed").unwrap();
        let pl = plan(&p.theme, cfg, FrameRate::FPS_25, None, 5.0, 60.0);
        assert_eq!(pl.loop_frames, 125);
        assert!(pl.seamless);
    }
}
