//! Easing curves. Every curve maps progress 0..=1 to an eased value with
//! `eval(0) == 0` and `eval(1) == 1` (overshoot curves may leave 0..=1 in between).

use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    Sine,
    Quad,
    Cubic,
    Quart,
    Quint,
    Expo,
    Circ,
    Back,
    Elastic,
    Bounce,
}

impl Family {
    pub const ALL: [Family; 10] = [
        Family::Sine,
        Family::Quad,
        Family::Cubic,
        Family::Quart,
        Family::Quint,
        Family::Expo,
        Family::Circ,
        Family::Back,
        Family::Elastic,
        Family::Bounce,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Family::Sine => "Sine",
            Family::Quad => "Quad",
            Family::Cubic => "Cubic",
            Family::Quart => "Quart",
            Family::Quint => "Quint",
            Family::Expo => "Expo",
            Family::Circ => "Circ",
            Family::Back => "Back",
            Family::Elastic => "Elastic",
            Family::Bounce => "Bounce",
        }
    }

    /// The "in" form of the curve.
    fn ease_in(self, t: f32) -> f32 {
        match self {
            Family::Sine => 1.0 - (t * PI / 2.0).cos(),
            Family::Quad => t * t,
            Family::Cubic => t * t * t,
            Family::Quart => t * t * t * t,
            Family::Quint => t * t * t * t * t,
            Family::Expo => {
                if t <= 0.0 {
                    0.0
                } else {
                    2f32.powf(10.0 * t - 10.0)
                }
            }
            Family::Circ => 1.0 - (1.0 - t * t).max(0.0).sqrt(),
            Family::Back => {
                let c1 = 1.70158;
                let c3 = c1 + 1.0;
                c3 * t * t * t - c1 * t * t
            }
            Family::Elastic => {
                if t <= 0.0 || t >= 1.0 {
                    t
                } else {
                    let c4 = (2.0 * PI) / 3.0;
                    -(2f32.powf(10.0 * t - 10.0)) * ((t * 10.0 - 10.75) * c4).sin()
                }
            }
            Family::Bounce => 1.0 - bounce_out(1.0 - t),
        }
    }
}

fn bounce_out(t: f32) -> f32 {
    let n1 = 7.5625;
    let d1 = 2.75;
    if t < 1.0 / d1 {
        n1 * t * t
    } else if t < 2.0 / d1 {
        let t = t - 1.5 / d1;
        n1 * t * t + 0.75
    } else if t < 2.5 / d1 {
        let t = t - 2.25 / d1;
        n1 * t * t + 0.9375
    } else {
        let t = t - 2.625 / d1;
        n1 * t * t + 0.984375
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    In,
    Out,
    InOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[derive(Default)]
pub enum Easing {
    #[default]
    Linear,
    /// Holds the start value until the next key, then jumps.
    Hold,
    /// CSS `cubic-bezier(x1, y1, x2, y2)`. x values are clamped to 0..=1.
    CubicBezier {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
    },
    Named {
        family: Family,
        direction: Direction,
    },
    /// Damped spring, settling exactly at 1.
    Spring {
        stiffness: f32,
        damping: f32,
        mass: f32,
    },
    /// Discrete steps (CSS `steps(n, end)`).
    Steps {
        count: u32,
    },
}

impl Easing {
    pub const EASE: Easing = Easing::bezier(0.25, 0.1, 0.25, 1.0);
    pub const EASE_IN: Easing = Easing::bezier(0.42, 0.0, 1.0, 1.0);
    pub const EASE_OUT: Easing = Easing::bezier(0.0, 0.0, 0.58, 1.0);
    pub const EASE_IN_OUT: Easing = Easing::bezier(0.42, 0.0, 0.58, 1.0);

    pub const fn bezier(x1: f32, y1: f32, x2: f32, y2: f32) -> Easing {
        Easing::CubicBezier { x1, y1, x2, y2 }
    }

    pub const fn named(family: Family, direction: Direction) -> Easing {
        Easing::Named { family, direction }
    }

    pub fn label(&self) -> String {
        match *self {
            Easing::Linear => "Linear".into(),
            Easing::Hold => "Hold".into(),
            Easing::CubicBezier { x1, y1, x2, y2 } => {
                format!("Bezier({x1:.2}, {y1:.2}, {x2:.2}, {y2:.2})")
            }
            Easing::Named { family, direction } => {
                let d = match direction {
                    Direction::In => "in",
                    Direction::Out => "out",
                    Direction::InOut => "in-out",
                };
                format!("{} {d}", family.label())
            }
            Easing::Spring { .. } => "Spring".into(),
            Easing::Steps { count } => format!("Steps({count})"),
        }
    }

    /// Evaluates the curve. Input is clamped to 0..=1; NaN maps to 0.
    pub fn eval(&self, t: f32) -> f32 {
        let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
        if t == 0.0 {
            return 0.0;
        }
        if t == 1.0 {
            return 1.0;
        }
        match *self {
            Easing::Linear => t,
            Easing::Hold => 0.0,
            Easing::CubicBezier { x1, y1, x2, y2 } => cubic_bezier(x1, y1, x2, y2, t),
            Easing::Named { family, direction } => match direction {
                Direction::In => family.ease_in(t),
                Direction::Out => 1.0 - family.ease_in(1.0 - t),
                Direction::InOut => {
                    if t < 0.5 {
                        family.ease_in(2.0 * t) / 2.0
                    } else {
                        1.0 - family.ease_in(2.0 - 2.0 * t) / 2.0
                    }
                }
            },
            Easing::Spring { stiffness, damping, mass } => spring(stiffness, damping, mass, t),
            Easing::Steps { count } => {
                let n = count.max(1) as f32;
                (t * n).floor() / n
            }
        }
    }

    /// Replaces non-finite parameters with defaults and clamps bezier x into 0..=1.
    pub fn sanitized(self) -> Easing {
        let f = |v: f32, d: f32| if v.is_finite() { v } else { d };
        match self {
            Easing::CubicBezier { x1, y1, x2, y2 } => Easing::CubicBezier {
                x1: f(x1, 0.25).clamp(0.0, 1.0),
                y1: f(y1, 0.1).clamp(-5.0, 6.0),
                x2: f(x2, 0.25).clamp(0.0, 1.0),
                y2: f(y2, 1.0).clamp(-5.0, 6.0),
            },
            Easing::Spring { stiffness, damping, mass } => Easing::Spring {
                stiffness: f(stiffness, 170.0).clamp(1.0, 10_000.0),
                damping: f(damping, 26.0).clamp(0.0, 1_000.0),
                mass: f(mass, 1.0).clamp(0.01, 100.0),
            },
            Easing::Steps { count } => Easing::Steps { count: count.clamp(1, 10_000) },
            e => e,
        }
    }
}

/// CSS cubic-bezier: solve x(s) = t for s, return y(s).
fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let x1 = if x1.is_finite() { x1.clamp(0.0, 1.0) } else { 0.25 } as f64;
    let x2 = if x2.is_finite() { x2.clamp(0.0, 1.0) } else { 0.25 } as f64;
    let y1 = if y1.is_finite() { y1 } else { 0.1 } as f64;
    let y2 = if y2.is_finite() { y2 } else { 1.0 } as f64;
    let t = t as f64;
    // Polynomial coefficients for B(s) = ((a s + b) s + c) s
    let cx = 3.0 * x1;
    let bx = 3.0 * (x2 - x1) - cx;
    let ax = 1.0 - cx - bx;
    let cy = 3.0 * y1;
    let by = 3.0 * (y2 - y1) - cy;
    let ay = 1.0 - cy - by;
    let sample_x = |s: f64| ((ax * s + bx) * s + cx) * s;
    let slope_x = |s: f64| (3.0 * ax * s + 2.0 * bx) * s + cx;

    // Newton-Raphson first, bisection if it doesn't converge.
    let mut s = t;
    let mut solved = false;
    for _ in 0..8 {
        let err = sample_x(s) - t;
        if err.abs() < 1e-7 {
            solved = true;
            break;
        }
        let d = slope_x(s);
        if d.abs() < 1e-6 {
            break;
        }
        s -= err / d;
    }
    if !solved || !(0.0..=1.0).contains(&s) {
        let (mut lo, mut hi) = (0.0f64, 1.0f64);
        s = t;
        for _ in 0..60 {
            let x = sample_x(s);
            if (x - t).abs() < 1e-7 {
                break;
            }
            if x < t {
                lo = s;
            } else {
                hi = s;
            }
            s = (lo + hi) / 2.0;
        }
    }
    (((ay * s + by) * s + cy) * s) as f32
}

fn spring(stiffness: f32, damping: f32, mass: f32, t: f32) -> f32 {
    let Easing::Spring { stiffness: k, damping: c, mass: m } =
        (Easing::Spring { stiffness, damping, mass }).sanitized()
    else {
        unreachable!()
    };
    let w0 = (k / m).sqrt();
    let zeta = c / (2.0 * (k * m).sqrt());
    // Map progress onto the time the spring needs to settle within 0.1%.
    let settle = if zeta < 1.0 {
        (1000f32).ln() / (zeta.max(0.02) * w0)
    } else {
        (1000f32).ln() / (w0 * (zeta - (zeta * zeta - 1.0).sqrt()).max(1e-3))
    };
    let x = t * settle.min(60.0);
    let raw = if zeta < 1.0 {
        let wd = w0 * (1.0 - zeta * zeta).sqrt();
        1.0 - (-zeta * w0 * x).exp() * ((wd * x).cos() + (zeta * w0 / wd) * (wd * x).sin())
    } else {
        // Critically / over-damped
        1.0 - (1.0 + w0 * x) * (-w0 * x).exp()
    };
    // Blend the residual away so eval(1) == 1 exactly.
    raw + (1.0 - raw) * t.powi(8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_easings() -> Vec<Easing> {
        let mut v = vec![
            Easing::Linear,
            Easing::Hold,
            Easing::EASE,
            Easing::EASE_IN_OUT,
            Easing::bezier(0.7, 0.0, 0.2, 1.0),
            Easing::bezier(0.2, 0.8, 0.2, 1.0),
            Easing::bezier(0.6, -0.5, 0.4, 1.5),
            Easing::Spring { stiffness: 170.0, damping: 26.0, mass: 1.0 },
            Easing::Spring { stiffness: 100.0, damping: 5.0, mass: 1.0 },
            Easing::Steps { count: 4 },
        ];
        for f in Family::ALL {
            for d in [Direction::In, Direction::Out, Direction::InOut] {
                v.push(Easing::named(f, d));
            }
        }
        v
    }

    #[test]
    fn endpoints_exact() {
        for e in all_easings() {
            assert_eq!(e.eval(0.0), 0.0, "{e:?}");
            assert_eq!(e.eval(1.0), 1.0, "{e:?}");
            assert_eq!(e.eval(-5.0), 0.0);
            assert_eq!(e.eval(5.0), 1.0);
            assert_eq!(e.eval(f32::NAN), 0.0);
        }
    }

    #[test]
    fn all_finite() {
        for e in all_easings() {
            for i in 0..=1000 {
                let v = e.eval(i as f32 / 1000.0);
                assert!(v.is_finite(), "{e:?} at {i}");
                assert!((-2.0..=3.0).contains(&v), "{e:?} at {i} = {v}");
            }
        }
    }

    #[test]
    fn bezier_matches_css_reference() {
        // Reference values from browser getComputedStyle sampling of `ease`.
        let e = Easing::EASE;
        assert!((e.eval(0.5) - 0.8024).abs() < 1e-3, "{}", e.eval(0.5));
        assert!((Easing::EASE_IN_OUT.eval(0.5) - 0.5).abs() < 1e-4);
        // Linear bezier is identity.
        let l = Easing::bezier(0.0, 0.0, 1.0, 1.0);
        for i in 0..=20 {
            let t = i as f32 / 20.0;
            assert!((l.eval(t) - t).abs() < 1e-4);
        }
    }

    #[test]
    fn monotone_beziers_are_monotone() {
        let e = Easing::bezier(0.7, 0.0, 0.2, 1.0);
        let mut prev = 0.0;
        for i in 0..=500 {
            let v = e.eval(i as f32 / 500.0);
            assert!(v >= prev - 1e-5);
            prev = v;
        }
    }

    #[test]
    fn degenerate_parameters() {
        let weird = [
            Easing::bezier(f32::NAN, f32::INFINITY, -3.0, 9.0),
            Easing::bezier(0.0, 0.0, 0.0, 0.0),
            Easing::bezier(1.0, 1.0, 1.0, 1.0),
            Easing::Spring { stiffness: 0.0, damping: f32::NAN, mass: 0.0 },
            Easing::Spring { stiffness: 1e9, damping: 1e9, mass: 1e-9 },
            Easing::Steps { count: 0 },
        ];
        for e in weird {
            for i in 0..=100 {
                assert!(e.eval(i as f32 / 100.0).is_finite(), "{e:?}");
            }
        }
    }

    #[test]
    fn serde_round_trip() {
        for e in all_easings() {
            let j = serde_json::to_string(&e).unwrap();
            assert_eq!(serde_json::from_str::<Easing>(&j).unwrap(), e);
        }
    }
}
