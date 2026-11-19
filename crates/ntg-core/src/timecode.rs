//! Frame rates, SMPTE timecode (including drop-frame) and duration parsing.

use serde::{Deserialize, Serialize};
use std::fmt;

/// A rational frame rate, e.g. 30000/1001 for 29.97.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FrameRate {
    pub num: u32,
    pub den: u32,
    /// Drop-frame timecode. Only meaningful for 29.97 and 59.94 (and multiples).
    #[serde(default)]
    pub drop_frame: bool,
}

impl Default for FrameRate {
    fn default() -> Self {
        Self::FPS_29_97_DF
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum TimecodeError {
    #[error("could not read {0:?} as a time; use hh:mm:ss:ff, hh:mm:ss, hh:mm, or a number with s/m/h/f")]
    Syntax(String),
    #[error("{field} is out of range in {input:?}")]
    Range { field: &'static str, input: String },
    #[error("{0:?} is not a valid drop-frame timecode (frames 00 and 01 are skipped at most minutes)")]
    DroppedFrame(String),
    #[error("invalid frame rate {0:?}")]
    BadRate(String),
}

impl FrameRate {
    pub const FPS_23_976: Self = Self::ndf(24000, 1001);
    pub const FPS_24: Self = Self::ndf(24, 1);
    pub const FPS_25: Self = Self::ndf(25, 1);
    pub const FPS_29_97: Self = Self::ndf(30000, 1001);
    pub const FPS_29_97_DF: Self = Self { num: 30000, den: 1001, drop_frame: true };
    pub const FPS_30: Self = Self::ndf(30, 1);
    pub const FPS_47_952: Self = Self::ndf(48000, 1001);
    pub const FPS_48: Self = Self::ndf(48, 1);
    pub const FPS_50: Self = Self::ndf(50, 1);
    pub const FPS_59_94: Self = Self::ndf(60000, 1001);
    pub const FPS_59_94_DF: Self = Self { num: 60000, den: 1001, drop_frame: true };
    pub const FPS_60: Self = Self::ndf(60, 1);

    /// Common rates as shown in NLE export dialogs.
    pub const PRESETS: [(&'static str, FrameRate); 12] = [
        ("23.976", Self::FPS_23_976),
        ("24", Self::FPS_24),
        ("25", Self::FPS_25),
        ("29.97 DF", Self::FPS_29_97_DF),
        ("29.97 NDF", Self::FPS_29_97),
        ("30", Self::FPS_30),
        ("47.952", Self::FPS_47_952),
        ("48", Self::FPS_48),
        ("50", Self::FPS_50),
        ("59.94 DF", Self::FPS_59_94_DF),
        ("59.94 NDF", Self::FPS_59_94),
        ("60", Self::FPS_60),
    ];

    pub const fn ndf(num: u32, den: u32) -> Self {
        Self { num, den, drop_frame: false }
    }

    /// Validated constructor. Drop-frame is cleared when the rate cannot use it.
    pub fn new(num: u32, den: u32, drop_frame: bool) -> Result<Self, TimecodeError> {
        if num == 0 || den == 0 || num / den > 1000 {
            return Err(TimecodeError::BadRate(format!("{num}/{den}")));
        }
        let mut r = Self { num, den, drop_frame };
        r.drop_frame = drop_frame && r.supports_drop_frame();
        Ok(r)
    }

    /// Parses "29.97", "29.97df", "59.94 DF", "30000/1001", "25".
    pub fn parse(s: &str) -> Result<Self, TimecodeError> {
        let raw = s.trim().to_ascii_lowercase();
        let bad = || TimecodeError::BadRate(s.to_string());
        let (body, df) = if let Some(b) = raw.strip_suffix("ndf") {
            (b.trim(), false)
        } else if let Some(b) = raw.strip_suffix("df") {
            (b.trim(), true)
        } else {
            (raw.trim_end_matches("fps").trim(), false)
        };
        let body = body.trim_end_matches("fps").trim();
        if let Some((n, d)) = body.split_once('/') {
            let n: u32 = n.trim().parse().map_err(|_| bad())?;
            let d: u32 = d.trim().parse().map_err(|_| bad())?;
            return Self::new(n, d, df);
        }
        let v: f64 = body.parse().map_err(|_| bad())?;
        if !v.is_finite() || v <= 0.0 || v > 1000.0 {
            return Err(bad());
        }
        // Snap NTSC-style rates (x/1.001) to their exact rational.
        let ntsc = (v * 1.001).round();
        if (v - ntsc / 1.001).abs() < 0.0015 && (v - v.round()).abs() > 0.01 {
            return Self::new(ntsc as u32 * 1000, 1001, df);
        }
        if (v - v.round()).abs() < 1e-9 {
            return Self::new(v.round() as u32, 1, df);
        }
        // Arbitrary decimal: keep three decimals of precision.
        Self::new((v * 1000.0).round() as u32, 1000, df)
    }

    pub fn fps(self) -> f64 {
        self.num as f64 / self.den as f64
    }

    /// Integer timecode base (30 for 29.97, 24 for 23.976, ...).
    pub fn nominal(self) -> u32 {
        ((self.num as f64 / self.den as f64).round() as u32).max(1)
    }

    pub fn supports_drop_frame(self) -> bool {
        self.den == 1001 && self.nominal().is_multiple_of(30)
    }

    fn is_df(self) -> bool {
        self.drop_frame && self.supports_drop_frame()
    }

    /// Frame numbers skipped at the start of each non-tenth minute.
    fn drop_count(self) -> u64 {
        if self.is_df() { self.nominal() as u64 / 15 } else { 0 }
    }

    /// Frame index nearest to `seconds` (rounds half up, clamps negatives to 0).
    pub fn seconds_to_frames(self, seconds: f64) -> u64 {
        if !seconds.is_finite() || seconds <= 0.0 {
            return 0;
        }
        let f = (seconds * self.num as f64 / self.den as f64).round();
        if f >= u64::MAX as f64 { u64::MAX } else { f as u64 }
    }

    pub fn frames_to_seconds(self, frames: u64) -> f64 {
        frames as f64 * self.den as f64 / self.num as f64
    }

    /// Label like "29.97 DF" or "25".
    pub fn label(self) -> String {
        for (name, r) in Self::PRESETS {
            if r == self {
                return name.to_string();
            }
        }
        let v = self.fps();
        let mut s = if (v - v.round()).abs() < 1e-9 { format!("{}", v.round()) } else { format!("{v:.3}") };
        if self.is_df() {
            s.push_str(" DF");
        }
        s
    }

    /// The ffmpeg `-r` argument (exact rational).
    pub fn ffmpeg_rate(self) -> String {
        format!("{}/{}", self.num, self.den)
    }
}

impl fmt::Display for FrameRate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label())
    }
}

/// A timecode value split into fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timecode {
    pub hours: u64,
    pub minutes: u8,
    pub seconds: u8,
    pub frames: u32,
    pub drop_frame: bool,
}

impl fmt::Display for Timecode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sep = if self.drop_frame { ';' } else { ':' };
        write!(f, "{:02}:{:02}:{:02}{}{:02}", self.hours, self.minutes, self.seconds, sep, self.frames)
    }
}

/// Converts a frame count to timecode at `rate`, applying drop-frame counting.
pub fn frames_to_timecode(frames: u64, rate: FrameRate) -> Timecode {
    let nominal = rate.nominal() as u64;
    let mut f = frames;
    if rate.is_df() {
        let drop = rate.drop_count();
        let per_min = nominal * 60 - drop;
        let per_10 = nominal * 600 - 9 * drop;
        let d = f / per_10;
        let m = f % per_10;
        f += 9 * drop * d;
        if m >= drop {
            f += drop * ((m - drop) / per_min);
        }
    }
    let ff = (f % nominal) as u32;
    let total_s = f / nominal;
    Timecode {
        hours: total_s / 3600,
        minutes: ((total_s / 60) % 60) as u8,
        seconds: (total_s % 60) as u8,
        frames: ff,
        drop_frame: rate.is_df(),
    }
}

pub fn format_timecode(frames: u64, rate: FrameRate) -> String {
    frames_to_timecode(frames, rate).to_string()
}

/// Converts timecode fields to a frame count. Rejects frame labels that drop-frame skips.
pub fn timecode_to_frames(tc: Timecode, rate: FrameRate, input: &str) -> Result<u64, TimecodeError> {
    let nominal = rate.nominal() as u64;
    let range = |field| TimecodeError::Range { field, input: input.to_string() };
    if tc.minutes >= 60 {
        return Err(range("minutes"));
    }
    if tc.seconds >= 60 {
        return Err(range("seconds"));
    }
    if tc.frames as u64 >= nominal {
        return Err(range("frames"));
    }
    let total_min =
        tc.hours.checked_mul(60).and_then(|v| v.checked_add(tc.minutes as u64)).ok_or_else(|| range("hours"))?;
    let base = tc
        .hours
        .checked_mul(3600)
        .and_then(|h| h.checked_add(tc.minutes as u64 * 60 + tc.seconds as u64))
        .and_then(|s| s.checked_mul(nominal))
        .and_then(|s| s.checked_add(tc.frames as u64))
        .ok_or_else(|| range("hours"))?;
    if rate.is_df() {
        let drop = rate.drop_count();
        if tc.seconds == 0 && (tc.frames as u64) < drop && !tc.minutes.is_multiple_of(10) {
            return Err(TimecodeError::DroppedFrame(input.to_string()));
        }
        Ok(base - drop * (total_min - total_min / 10))
    } else {
        Ok(base)
    }
}

/// Parses a duration or timecode into frames.
///
/// Accepted forms:
/// - `hh:mm:ss:ff` / `hh:mm:ss;ff` / `hh:mm:ss.ff` (timecode at `rate`)
/// - `hh:mm:ss`
/// - `hh:mm`
/// - plain numbers with a unit: `90s`, `1.5m`, `2h`, `300f`; a bare number means seconds.
pub fn parse_duration(input: &str, rate: FrameRate) -> Result<u64, TimecodeError> {
    let s = input.trim();
    let syntax = || TimecodeError::Syntax(input.to_string());
    if s.is_empty() || s.len() > 64 {
        return Err(syntax());
    }
    if s.contains(':') || s.contains(';') {
        let parts: Vec<&str> = s.split([':', ';']).collect();
        let nums: Vec<u64> = parts
            .iter()
            .map(|p| {
                let p = p.trim();
                if p.is_empty() || p.len() > 12 || !p.bytes().all(|b| b.is_ascii_digit()) {
                    Err(syntax())
                } else {
                    p.parse::<u64>().map_err(|_| syntax())
                }
            })
            .collect::<Result<_, _>>()?;
        let small = |v: u64, field| -> Result<u8, TimecodeError> {
            if v >= 60 { Err(TimecodeError::Range { field, input: input.to_string() }) } else { Ok(v as u8) }
        };
        let tc = match nums.as_slice() {
            [h, m] => {
                Timecode { hours: *h, minutes: small(*m, "minutes")?, seconds: 0, frames: 0, drop_frame: rate.is_df() }
            }
            [h, m, sec] => Timecode {
                hours: *h,
                minutes: small(*m, "minutes")?,
                seconds: small(*sec, "seconds")?,
                frames: 0,
                drop_frame: rate.is_df(),
            },
            [h, m, sec, f] => Timecode {
                hours: *h,
                minutes: small(*m, "minutes")?,
                seconds: small(*sec, "seconds")?,
                frames: u32::try_from(*f).map_err(|_| syntax())?,
                drop_frame: rate.is_df(),
            },
            _ => return Err(syntax()),
        };
        // hh:mm and hh:mm:ss are wall-clock durations: convert by real time so a
        // 30-minute show is exactly 30 minutes long even at 29.97.
        if nums.len() < 4 {
            let secs = tc.hours as f64 * 3600.0 + tc.minutes as f64 * 60.0 + tc.seconds as f64;
            if tc.hours > 10_000 {
                return Err(TimecodeError::Range { field: "hours", input: input.to_string() });
            }
            return Ok(rate.seconds_to_frames(secs));
        }
        return timecode_to_frames(tc, rate, input);
    }
    // Dotted timecode hh.mm.ss.ff is ambiguous with decimals; only accept 4 groups.
    if s.matches('.').count() == 3 {
        return parse_duration(&s.replace('.', ":"), rate);
    }
    let lower = s.to_ascii_lowercase();
    let (num, mult): (&str, Option<f64>) = if let Some(n) = lower.strip_suffix('f') {
        (n, None)
    } else if let Some(n) = lower.strip_suffix('h') {
        (n, Some(3600.0))
    } else if let Some(n) = lower.strip_suffix('m') {
        (n, Some(60.0))
    } else if let Some(n) = lower.strip_suffix('s') {
        (n, Some(1.0))
    } else {
        (lower.as_str(), Some(1.0))
    };
    let v: f64 = num.trim().parse().map_err(|_| syntax())?;
    if !v.is_finite() || v < 0.0 {
        return Err(syntax());
    }
    match mult {
        None => {
            if v.fract() != 0.0 || v > 1e12 {
                return Err(syntax());
            }
            Ok(v as u64)
        }
        Some(m) => {
            if v * m > 1e9 {
                return Err(TimecodeError::Range { field: "hours", input: input.to_string() });
            }
            Ok(rate.seconds_to_frames(v * m))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DF: FrameRate = FrameRate::FPS_29_97_DF;

    #[test]
    fn df_known_points() {
        assert_eq!(format_timecode(0, DF), "00:00:00;00");
        assert_eq!(format_timecode(1799, DF), "00:00:59;29");
        assert_eq!(format_timecode(1800, DF), "00:01:00;02");
        assert_eq!(format_timecode(17982, DF), "00:10:00;00");
        assert_eq!(format_timecode(107892, DF), "01:00:00;00");
        assert_eq!(format_timecode(107892 * 24, DF), "24:00:00;00");
        let df60 = FrameRate::FPS_59_94_DF;
        assert_eq!(format_timecode(3600, df60), "00:01:00;04");
    }

    #[test]
    fn df_rejects_dropped_labels() {
        assert!(matches!(parse_duration("00:01:00;00", DF), Err(TimecodeError::DroppedFrame(_))));
        assert!(matches!(parse_duration("00:01:00;01", DF), Err(TimecodeError::DroppedFrame(_))));
        assert_eq!(parse_duration("00:01:00;02", DF).unwrap(), 1800);
        assert_eq!(parse_duration("00:10:00;00", DF).unwrap(), 17982);
    }

    #[test]
    fn df_round_trip_24h() {
        let rate = DF;
        let day = 107892 * 24;
        for f in (0..day + 5000).step_by(997).chain([1799, 1800, 1801, 17981, 17982, 17983]) {
            let tc = frames_to_timecode(f, rate);
            assert_eq!(timecode_to_frames(tc, rate, "").unwrap(), f, "frame {f} -> {tc}");
        }
    }

    #[test]
    fn ndf_basics() {
        let r = FrameRate::FPS_25;
        assert_eq!(format_timecode(25 * 3600, r), "01:00:00:00");
        assert_eq!(parse_duration("00:00:10:00", r).unwrap(), 250);
        assert_eq!(parse_duration("00:00:10", r).unwrap(), 250);
        assert_eq!(parse_duration("01:30", r).unwrap(), 25 * 5400);
    }

    #[test]
    fn wall_clock_durations_at_ntsc() {
        // 30 real minutes at 29.97 = 53946.05 frames -> 53946
        assert_eq!(parse_duration("00:30", FrameRate::FPS_29_97).unwrap(), 53946);
        assert_eq!(parse_duration("00:00:30", FrameRate::FPS_29_97).unwrap(), 899);
    }

    #[test]
    fn unit_suffixes() {
        let r = FrameRate::FPS_30;
        assert_eq!(parse_duration("90s", r).unwrap(), 2700);
        assert_eq!(parse_duration("1.5m", r).unwrap(), 2700);
        assert_eq!(parse_duration("300f", r).unwrap(), 300);
        assert_eq!(parse_duration("12", r).unwrap(), 360);
        assert!(parse_duration("1.5f", r).is_err());
        assert!(parse_duration("-3s", r).is_err());
        assert!(parse_duration("nan", r).is_err());
        assert!(parse_duration("inf", r).is_err());
    }

    #[test]
    fn junk_is_rejected() {
        let r = FrameRate::FPS_30;
        for s in [
            "",
            ":",
            "::",
            "1:2:3:4:5",
            "aa:bb",
            "00:61:00",
            "00:00:60",
            "00:00:00:30",
            "1e400s",
            "１２:００",
            "99999999999999999999:00",
        ] {
            assert!(parse_duration(s, r).is_err(), "{s:?} should fail");
        }
    }

    #[test]
    fn rate_parsing() {
        assert_eq!(FrameRate::parse("29.97").unwrap(), FrameRate::FPS_29_97);
        assert_eq!(FrameRate::parse("29.97 DF").unwrap(), FrameRate::FPS_29_97_DF);
        assert_eq!(FrameRate::parse("59.94df").unwrap(), FrameRate::FPS_59_94_DF);
        assert_eq!(FrameRate::parse("23.976").unwrap(), FrameRate::FPS_23_976);
        assert_eq!(FrameRate::parse("30000/1001").unwrap(), FrameRate::FPS_29_97);
        assert_eq!(FrameRate::parse("25fps").unwrap(), FrameRate::FPS_25);
        // DF is silently cleared where it does not exist.
        assert!(!FrameRate::parse("25 df").unwrap().drop_frame);
        assert!(FrameRate::parse("0").is_err());
        assert!(FrameRate::parse("1/0").is_err());
        assert!(FrameRate::parse("abc").is_err());
    }

    #[test]
    fn labels() {
        assert_eq!(FrameRate::FPS_29_97_DF.label(), "29.97 DF");
        assert_eq!(FrameRate::new(120, 1, false).unwrap().label(), "120");
        assert_eq!(FrameRate::FPS_23_976.ffmpeg_rate(), "24000/1001");
    }
}
