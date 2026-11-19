//! Evaluates the whole graphic at a moment in time.
//!
//! Everything is a pure function of `(project, t)`: no timers, no state. That
//! makes scrubbing, preview and export agree frame-for-frame, and lets
//! separately exported clips line up when cut together.

use crate::easing::Easing;
use crate::model::*;
use crate::parse;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Enter,
    Hold,
    Exit,
}

/// The header of one configuration at one moment.
#[derive(Clone, Debug, PartialEq)]
pub struct HeaderState {
    pub config: usize,
    /// Index into the parsed queue (headline / chip modes).
    pub item: usize,
    pub phase: Phase,
    pub pose: HeaderPose,
    /// Highlight amount per speaker, 0..=1.
    pub speaker_active: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BugState {
    pub config: usize,
    pub opacity: f32,
    /// Info line position in rows (fractional while rolling).
    pub info_pos: f32,
    /// Opacity of the live dot.
    pub pulse: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CrawlState {
    pub config: usize,
    pub opacity: f32,
    /// Distance travelled in reference pixels (t × speed). The renderer wraps it.
    pub distance: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub t: f64,
    /// Drawn back to front (outgoing first).
    pub headers: Vec<HeaderState>,
    pub bugs: Vec<BugState>,
    pub crawls: Vec<CrawlState>,
    /// Configuration on air (for the preview label), if any.
    pub on_air: Option<usize>,
    pub header_offset: (f32, f32),
    pub header_opacity: f32,
    pub bug_offset: (f32, f32),
    pub bug_opacity: f32,
    pub crawl_offset: (f32, f32),
    pub crawl_opacity: f32,
    pub master_opacity: f32,
    pub master_scale: f32,
    pub eq: [f32; 3],
}

/// Number of items the header cycles through for a configuration.
pub fn item_count(cfg: &Configuration) -> usize {
    match cfg.mode {
        HeaderMode::Headline | HeaderMode::Chip => parse::lines(&cfg.queue).len().max(1),
        HeaderMode::Speakers | HeaderMode::None => 1,
    }
}

pub fn speaker_count(cfg: &Configuration) -> usize {
    parse::speakers(&cfg.speakers, 4).len().max(1)
}

pub fn info_count(cfg: &Configuration) -> usize {
    parse::lines(&cfg.bug.info).len()
}

pub fn hold_seconds(theme: &Theme, cfg: &Configuration) -> f64 {
    cfg.hold_seconds.unwrap_or(theme.motion.hold_seconds).max(0.0) as f64
}

pub fn header_visible(theme: &Theme, cfg: &Configuration) -> bool {
    cfg.mode != HeaderMode::None && theme.motion.playback != Playback::Hidden
}

/// Seconds of one enter → hold → exit → gap cycle.
pub fn cycle_seconds(theme: &Theme, cfg: &Configuration) -> f64 {
    let m = &theme.motion;
    (m.enter.duration() + hold_seconds(theme, cfg) + m.exit.duration() + m.gap_seconds as f64).max(1.0 / 1000.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Local {
    item: usize,
    phase: Phase,
    /// Seconds into the phase.
    phase_t: f64,
    /// Seconds spent holding (for speaker cycling).
    hold_t: f64,
}

/// Header state `tau` seconds after the configuration's header started.
fn header_local(theme: &Theme, cfg: &Configuration, tau: f64) -> Option<Local> {
    if !header_visible(theme, cfg) || tau < 0.0 || !tau.is_finite() {
        return None;
    }
    let m = &theme.motion;
    let enter = m.enter.duration();
    match m.playback {
        Playback::Hidden => None,
        Playback::Static => Some(Local { item: 0, phase: Phase::Hold, phase_t: tau, hold_t: tau }),
        Playback::Once => {
            if tau < enter {
                Some(Local { item: 0, phase: Phase::Enter, phase_t: tau, hold_t: 0.0 })
            } else {
                Some(Local { item: 0, phase: Phase::Hold, phase_t: tau - enter, hold_t: tau - enter })
            }
        }
        Playback::Loop => {
            let n = item_count(cfg);
            let hold = hold_seconds(theme, cfg);
            let exit = m.exit.duration();
            let cycle = cycle_seconds(theme, cfg);
            let c = (tau / cycle).floor();
            let u = tau - c * cycle;
            let item = (c as u64 % n as u64) as usize;
            if u < enter {
                Some(Local { item, phase: Phase::Enter, phase_t: u, hold_t: 0.0 })
            } else if u < enter + hold {
                Some(Local { item, phase: Phase::Hold, phase_t: u - enter, hold_t: u - enter })
            } else if u < enter + hold + exit {
                Some(Local { item, phase: Phase::Exit, phase_t: u - enter - hold, hold_t: hold })
            } else {
                None
            }
        }
    }
}

fn pose(theme: &Theme, l: &Local) -> HeaderPose {
    let m = &theme.motion;
    match l.phase {
        Phase::Enter => m.enter.sample(l.phase_t),
        Phase::Hold => HeaderPose::SHOWN,
        Phase::Exit => m.exit.sample(l.phase_t),
    }
}

fn speaker_activity(theme: &Theme, cfg: &Configuration, hold_t: f64) -> Vec<f32> {
    if cfg.mode != HeaderMode::Speakers {
        return Vec::new();
    }
    let n = speaker_count(cfg);
    if n < 2 {
        return vec![1.0; n];
    }
    match cfg.active_speaker {
        ActiveSpeaker::All => vec![1.0; n],
        ActiveSpeaker::Fixed(i) => (0..n).map(|k| if k == i as usize { 1.0 } else { 0.0 }).collect(),
        ActiveSpeaker::Cycle => {
            let m = &theme.motion;
            let sc = m.speaker_cycle_seconds.max(0.01) as f64;
            let k = (hold_t.max(0.0) / sc).floor();
            let cur = (k as u64 % n as u64) as usize;
            let fade = m.speaker_fade_seconds as f64;
            let p = if k < 1.0 || fade <= 0.0 { 1.0 } else { Easing::EASE.eval(((hold_t - k * sc) / fade) as f32) };
            let prev = (cur + n - 1) % n;
            (0..n)
                .map(|i| {
                    if i == cur {
                        p
                    } else if i == prev && k >= 1.0 {
                        1.0 - p
                    } else {
                        0.0
                    }
                })
                .collect()
        }
    }
}

/// Bug info roll position (rows) at absolute time `t`.
///
/// Each entry shows for `info_seconds`; the roll into the next entry happens at
/// the end of that time. Row `n` is a copy of row 0, so the position is
/// periodic with period `n × info_seconds` from t = 0.
pub fn info_position(theme: &Theme, n: usize, t: f64) -> f32 {
    if n < 2 || t <= 0.0 || !t.is_finite() {
        return 0.0;
    }
    let b = &theme.bug;
    let p = b.info_seconds.max(0.05) as f64;
    let roll = (b.info_roll_seconds as f64).clamp(0.0, p);
    let s = (t / p).floor();
    let u = t - s * p;
    let row = (s as u64 % n as u64) as f32;
    if u < p - roll || roll <= 0.0 { row } else { row + b.info_ease.eval(((u - (p - roll)) / roll) as f32) }
}

/// Live dot opacity at absolute time `t` (CSS ease-in-out between 1 and min).
pub fn pulse(theme: &Theme, t: f64) -> f32 {
    let b = &theme.bug;
    let p = b.pulse_seconds.max(0.05) as f64;
    let phase = (t.rem_euclid(p) / p) as f32;
    let min = b.pulse_min_opacity;
    if phase < 0.5 {
        1.0 + (min - 1.0) * Easing::EASE_IN_OUT.eval(phase * 2.0)
    } else {
        min + (1.0 - min) * Easing::EASE_IN_OUT.eval((phase - 0.5) * 2.0)
    }
}

/// Equalizer bar levels 0..=1 at absolute time `t`.
pub fn eq_levels(theme: &Theme, t: f64) -> [f32; 3] {
    let p = theme.motion.eq_seconds.max(0.05) as f64;
    let delays = [0.0, p * 0.15 / 0.9, p * 0.3 / 0.9];
    delays.map(|d| {
        let ph = ((t - d).rem_euclid(p) / p) as f32;
        if ph < 0.5 { Easing::EASE_IN_OUT.eval(ph * 2.0) } else { 1.0 - Easing::EASE_IN_OUT.eval((ph - 0.5) * 2.0) }
    })
}

/// Where each segment starts and how long its header waits for the previous
/// header to clear.
#[derive(Clone, Debug)]
pub struct Placement {
    pub starts: Vec<f64>,
    pub leads: Vec<f64>,
    pub configs: Vec<Option<usize>>,
    pub end: f64,
}

pub fn placement(p: &Project) -> Placement {
    let mut starts = Vec::with_capacity(p.rundown.segments.len());
    let mut leads = Vec::with_capacity(p.rundown.segments.len());
    let mut configs = Vec::with_capacity(p.rundown.segments.len());
    let mut acc = 0.0;
    for (k, s) in p.rundown.segments.iter().enumerate() {
        starts.push(acc);
        let ci = p.config_index(&s.config);
        configs.push(ci);
        let lead = if k == 0 { 0.0 } else { outgoing_lead(p, configs[k - 1], starts[k - 1], leads[k - 1], acc).1 };
        leads.push(lead);
        acc += s.duration.max(0.0);
    }
    Placement { starts, leads, configs, end: acc }
}

/// For a switch at `switch_t` away from `prev`, returns the outgoing header's
/// local state at the switch and the wait before the next header may enter.
fn outgoing_lead(
    p: &Project,
    prev: Option<usize>,
    prev_start: f64,
    prev_lead: f64,
    switch_t: f64,
) -> (Option<Local>, f64) {
    let theme = &p.theme;
    let Some(ci) = prev else { return (None, 0.0) };
    let cfg = &p.configs[ci];
    let st = header_local(theme, cfg, switch_t - prev_start - prev_lead);
    let gap = theme.motion.gap_seconds as f64;
    let exit = theme.motion.exit.duration();
    match st {
        None => (None, 0.0),
        Some(l) => match l.phase {
            Phase::Enter | Phase::Hold => (Some(l), exit + gap),
            Phase::Exit => (Some(l), (exit - l.phase_t).max(0.0) + gap),
        },
    }
}

/// Evaluates the scene at timeline time `t` (seconds).
pub fn evaluate(p: &Project, t: f64) -> Scene {
    evaluate_with(p, &placement(p), t)
}

pub fn evaluate_with(p: &Project, pl: &Placement, t: f64) -> Scene {
    let t = if t.is_finite() { t.max(0.0) } else { 0.0 };
    let theme = &p.theme;
    let fade = theme.motion.component_fade_seconds as f64;

    // Which segment is on air, and the one before it.
    let n = pl.starts.len();
    if n == 0 {
        return Scene {
            t,
            headers: Vec::new(),
            bugs: Vec::new(),
            crawls: Vec::new(),
            on_air: None,
            header_offset: (0.0, 0.0),
            header_opacity: 1.0,
            bug_offset: (0.0, 0.0),
            bug_opacity: 1.0,
            crawl_offset: (0.0, 0.0),
            crawl_opacity: 1.0,
            master_opacity: 1.0,
            master_scale: 1.0,
            eq: [0.0; 3],
        };
    }
    let mut k = pl.starts.partition_point(|&s| s <= t).saturating_sub(1);
    // Skip zero-length segments that end exactly at t.
    while k + 1 < n && pl.starts[k + 1] <= t {
        k += 1;
    }
    let after_end = p.rundown.outro && t >= pl.end;
    let (cur_cfg, cur_start, cur_lead, prev_cfg, prev_start, prev_lead) = if after_end {
        let last = n - 1;
        (None, pl.end, 0.0, pl.configs[last], pl.starts[last], pl.leads[last])
    } else if k == 0 {
        (pl.configs[0], 0.0, pl.leads[0], None, 0.0, 0.0)
    } else {
        (pl.configs[k], pl.starts[k], pl.leads[k], pl.configs[k - 1], pl.starts[k - 1], pl.leads[k - 1])
    };
    let has_prev_segment = after_end || k > 0;

    let mut scene = Scene {
        t,
        headers: Vec::new(),
        bugs: Vec::new(),
        crawls: Vec::new(),
        on_air: cur_cfg,
        header_offset: (p.prop(Prop::HeaderX, t), p.prop(Prop::HeaderY, t)),
        header_opacity: p.prop(Prop::HeaderOpacity, t),
        bug_offset: (p.prop(Prop::BugX, t), p.prop(Prop::BugY, t)),
        bug_opacity: p.prop(Prop::BugOpacity, t),
        crawl_offset: (p.prop(Prop::CrawlX, t), p.prop(Prop::CrawlY, t)),
        crawl_opacity: p.prop(Prop::CrawlOpacity, t),
        master_opacity: p.prop(Prop::MasterOpacity, t),
        master_scale: p.prop(Prop::MasterScale, t),
        eq: eq_levels(theme, t),
    };

    // ---- headers
    let since_switch = t - cur_start;
    if has_prev_segment {
        let (st, _) = outgoing_lead(p, prev_cfg, prev_start, prev_lead, cur_start);
        if let (Some(l), Some(pc)) = (st, prev_cfg) {
            let exit_dur = theme.motion.exit.duration();
            let into_exit = match l.phase {
                Phase::Exit => l.phase_t + since_switch,
                _ => since_switch,
            };
            if into_exit < exit_dur {
                let cfg = &p.configs[pc];
                scene.headers.push(HeaderState {
                    config: pc,
                    item: l.item,
                    phase: Phase::Exit,
                    pose: theme.motion.exit.sample(into_exit),
                    speaker_active: speaker_activity(theme, cfg, l.hold_t),
                });
            }
        }
    }
    if let Some(ci) = cur_cfg {
        let cfg = &p.configs[ci];
        if let Some(l) = header_local(theme, cfg, t - cur_start - cur_lead) {
            scene.headers.push(HeaderState {
                config: ci,
                item: l.item,
                phase: l.phase,
                pose: pose(theme, &l),
                speaker_active: speaker_activity(theme, cfg, l.hold_t),
            });
        }
    }

    // ---- bug and crawl: outgoing stays solid underneath while the incoming fades in.
    let progress = |since: f64| {
        if fade <= 0.0 { 1.0 } else { Easing::EASE.eval((since / fade) as f32) }
    };
    let intro_instant = !has_prev_segment && !p.rundown.intro;
    let p_in = if intro_instant { 1.0 } else { progress(since_switch) };
    let prev_shows =
        |f: &dyn Fn(&Configuration) -> bool| has_prev_segment && prev_cfg.is_some_and(|c| f(&p.configs[c]));
    let cur_shows = |f: &dyn Fn(&Configuration) -> bool| cur_cfg.is_some_and(|c| f(&p.configs[c]));

    let bug_on = |c: &Configuration| c.bug.show;
    let crawl_on = |c: &Configuration| c.crawl.show && !parse::lines(&c.crawl.items).is_empty();

    let mk_bug = |ci: usize, opacity: f32| BugState {
        config: ci,
        opacity,
        info_pos: info_position(theme, info_count(&p.configs[ci]), t),
        pulse: pulse(theme, t),
    };
    let distance = t * theme.crawl.speed as f64;

    let (pb, cb) = (prev_shows(&bug_on), cur_shows(&bug_on));
    if pb && p_in < 1.0 {
        let same = cb && prev_cfg == cur_cfg;
        if !same {
            scene.bugs.push(mk_bug(prev_cfg.unwrap(), if cb { 1.0 } else { 1.0 - p_in }));
        }
    }
    if cb {
        let same_as_prev = pb && prev_cfg == cur_cfg;
        scene.bugs.push(mk_bug(cur_cfg.unwrap(), if same_as_prev { 1.0 } else { p_in }));
    }

    let (pc, cc) = (prev_shows(&crawl_on), cur_shows(&crawl_on));
    if pc && p_in < 1.0 {
        let same = cc && prev_cfg == cur_cfg;
        if !same {
            scene.crawls.push(CrawlState {
                config: prev_cfg.unwrap(),
                opacity: if cc { 1.0 } else { 1.0 - p_in },
                distance,
            });
        }
    }
    if cc {
        let same_as_prev = pc && prev_cfg == cur_cfg;
        scene.crawls.push(CrawlState {
            config: cur_cfg.unwrap(),
            opacity: if same_as_prev { 1.0 } else { p_in },
            distance,
        });
    }
    scene
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets;

    fn single(cfg_id: &str) -> Project {
        let mut p = presets::ntv_project();
        p.rundown = Rundown {
            segments: vec![Segment { config: cfg_id.into(), duration: 100.0, note: String::new() }],
            intro: true,
            outro: false,
        };
        p
    }

    #[test]
    fn header_cycles_through_queue() {
        let p = single("general");
        let cyc = cycle_seconds(&p.theme, p.config("general").unwrap());
        assert!((cyc - (0.9 + 8.0 + 0.8 + 0.5)).abs() < 1e-6);
        let s0 = evaluate(&p, 0.0);
        assert_eq!(s0.headers.len(), 1);
        assert_eq!(s0.headers[0].phase, Phase::Enter);
        let s1 = evaluate(&p, 5.0);
        assert_eq!(s1.headers[0].phase, Phase::Hold);
        assert_eq!(s1.headers[0].pose, HeaderPose::SHOWN);
        let s2 = evaluate(&p, cyc + 5.0);
        assert_eq!(s2.headers[0].item, 1);
        // In the gap nothing is drawn
        let s3 = evaluate(&p, cyc - 0.1);
        assert!(s3.headers.is_empty());
        // Wraps after 4 items
        assert_eq!(evaluate(&p, 4.0 * cyc + 5.0).headers[0].item, 0);
    }

    #[test]
    fn switch_plays_exit_then_enter() {
        let p = presets::ntv_project(); // general 40s, on-location 30s, breaking 30s
        // At 40s general is mid-hold of its 4th cycle -> forced exit.
        let s = evaluate(&p, 40.2);
        assert_eq!(s.headers.len(), 1);
        assert_eq!(s.headers[0].phase, Phase::Exit);
        assert_eq!(p.configs[s.headers[0].config].id, "general");
        // After exit + gap the new header enters.
        let s = evaluate(&p, 40.0 + 0.8 + 0.5 + 0.1);
        assert_eq!(s.headers.len(), 1);
        assert_eq!(p.configs[s.headers[0].config].id, "on-location");
        assert_eq!(s.headers[0].phase, Phase::Enter);
    }

    #[test]
    fn outro_clears_everything() {
        let p = presets::ntv_project();
        let end = p.rundown.total_seconds();
        let s = evaluate(&p, end + 5.0);
        assert!(s.headers.is_empty() && s.bugs.is_empty() && s.crawls.is_empty());
        let s = evaluate(&p, end + 0.1);
        assert!(!s.bugs.is_empty(), "bug fades out rather than cutting");
        assert!(s.bugs[0].opacity < 1.0);
    }

    #[test]
    fn intro_fades_components() {
        let p = single("general");
        let s = evaluate(&p, 0.1);
        assert!(s.bugs[0].opacity > 0.0 && s.bugs[0].opacity < 1.0);
        let mut q = p.clone();
        q.rundown.intro = false;
        assert_eq!(evaluate(&q, 0.0).bugs[0].opacity, 1.0);
    }

    #[test]
    fn speakers_cycle() {
        let p = single("desk");
        let enter = p.theme.motion.enter.duration();
        let a = evaluate(&p, enter + 1.0);
        assert_eq!(a.headers[0].speaker_active, vec![1.0, 0.0]);
        let b = evaluate(&p, enter + 3.2 + 1.0);
        assert_eq!(b.headers[0].speaker_active, vec![0.0, 1.0]);
    }

    #[test]
    fn info_roll_wraps() {
        let th = Theme::default();
        assert_eq!(info_position(&th, 4, 0.0), 0.0);
        assert_eq!(info_position(&th, 4, 1.0), 0.0);
        assert_eq!(info_position(&th, 4, 3.2 + 1.0), 1.0);
        let mid = info_position(&th, 4, 3.2 - 0.25);
        assert!(mid > 0.0 && mid < 1.0);
        // The last entry rolls into the copy of the first.
        let end = info_position(&th, 4, 4.0 * 3.2 - 0.001);
        assert!(end > 3.9 && end <= 4.0);
        // Periodic
        for i in 0..100 {
            let t = i as f64 * 0.137;
            let d = (info_position(&th, 4, t) - info_position(&th, 4, t + 4.0 * 3.2)).rem_euclid(4.0);
            assert!(d < 1e-3 || 4.0 - d < 1e-3, "t={t} d={d}");
        }
    }

    #[test]
    fn pulse_range() {
        let th = Theme::default();
        assert!((pulse(&th, 0.0) - 1.0).abs() < 1e-6);
        assert!((pulse(&th, 1.2) - 0.35).abs() < 1e-3);
        for i in 0..1000 {
            let v = pulse(&th, i as f64 * 0.01);
            assert!((0.34..=1.0001).contains(&v));
        }
    }

    #[test]
    fn hostile_times() {
        let p = presets::ntv_project();
        for t in [f64::NAN, f64::INFINITY, -1.0, 1e15, f64::MAX] {
            let _ = evaluate(&p, t);
        }
    }

    #[test]
    fn zero_length_segments() {
        let mut p = presets::ntv_project();
        p.rundown.segments = vec![
            Segment { config: "general".into(), duration: 0.0, note: String::new() },
            Segment { config: "breaking".into(), duration: 0.0, note: String::new() },
            Segment { config: "desk".into(), duration: 10.0, note: String::new() },
        ];
        let s = evaluate(&p, 0.0);
        assert_eq!(s.on_air.map(|i| p.configs[i].id.clone()), Some("desk".into()));
    }

    #[test]
    fn same_config_back_to_back_no_flicker() {
        let mut p = presets::ntv_project();
        p.rundown.segments = vec![
            Segment { config: "general".into(), duration: 10.0, note: String::new() },
            Segment { config: "general".into(), duration: 10.0, note: String::new() },
        ];
        let s = evaluate(&p, 10.05);
        assert_eq!(s.bugs.len(), 1);
        assert_eq!(s.bugs[0].opacity, 1.0);
        assert_eq!(s.crawls[0].opacity, 1.0);
    }
}
