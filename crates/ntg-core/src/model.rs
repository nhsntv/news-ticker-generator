//! Project data model. Every visual value lives here so the UI can edit it and
//! project files can store it. Structs use `#[serde(default)]` so files written
//! by older or newer versions still load (unknown fields are ignored, missing
//! fields take defaults).

use crate::color::Rgba;
use crate::easing::Easing;
use crate::keyframe::{Key, Track};
use crate::parse::SubStyle;
use crate::timecode::FrameRate;
use serde::{Deserialize, Serialize};

pub const FORMAT_VERSION: u32 = 1;

/// Coordinates are authored on a 1920×1080 reference canvas and scaled to the
/// output resolution.
pub const REF_WIDTH: f32 = 1920.0;
pub const REF_HEIGHT: f32 = 1080.0;

// ---------------------------------------------------------------- fonts

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct FontSpec {
    pub family: String,
    pub weight: u16,
    pub italic: bool,
}

impl Default for FontSpec {
    fn default() -> Self {
        Self::new("Roboto Condensed", 700)
    }
}

impl FontSpec {
    pub fn new(family: &str, weight: u16) -> Self {
        Self { family: family.to_string(), weight, italic: false }
    }
    pub fn with_weight(&self, weight: u16) -> Self {
        Self { weight, ..self.clone() }
    }
}

/// Font + size + tracking for one text role.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextStyle {
    pub font: FontSpec,
    /// Pixels on the reference canvas.
    pub size: f32,
    /// Em units (0.02 = 2% of the font size).
    pub tracking: f32,
    pub line_height: f32,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self { font: FontSpec::default(), size: 26.0, tracking: 0.0, line_height: 1.1 }
    }
}

impl TextStyle {
    pub fn new(font: FontSpec, size: f32, tracking: f32) -> Self {
        Self { font, size, tracking, line_height: 1.1 }
    }
}

// ---------------------------------------------------------------- theme

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    #[default]
    Standard,
    Inverted,
    Silver,
}

impl Tone {
    pub const ALL: [Tone; 3] = [Tone::Standard, Tone::Inverted, Tone::Silver];
    pub fn label(self) -> &'static str {
        match self {
            Tone::Standard => "Standard",
            Tone::Inverted => "Inverted",
            Tone::Silver => "Silver",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Palette {
    pub primary: Rgba,
    pub secondary: Rgba,
    pub light: Rgba,
    /// Preview-only background (never exported when alpha is on).
    pub preview_bg: Rgba,
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            primary: Rgba::rgb(0x22, 0x2E, 0x5F),
            secondary: Rgba::rgb(0xC0, 0xC0, 0xC0),
            light: Rgba::WHITE,
            preview_bg: Rgba::rgb(0x12, 0x15, 0x1C),
        }
    }
}

/// Resolved colors for one tone. Each slot can be overridden in the theme.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Slots<T> {
    pub tab_bg: T,
    pub tab_fg: T,
    pub tab_edge: T,
    pub panel_bg: T,
    pub panel_fg: T,
    pub panel_edge: T,
    pub wipe: T,
    pub wipe_edge: T,
    pub byline_divider: T,
    pub speaker_active_bg: T,
    pub speaker_active_fg: T,
    pub speaker_divider: T,
    pub location_bg: T,
    pub location_fg: T,
    pub bug_tag_bg: T,
    pub bug_tag_fg: T,
    pub bug_tag_edge: T,
    pub bug_box_bg: T,
    pub bug_box_edge: T,
    pub bug_info_fg: T,
    pub logo_chip_bg: T,
    pub logo_chip_fg: T,
    pub crawl_bg: T,
    pub crawl_fg: T,
    pub crawl_separator: T,
    pub crawl_tag_bg: T,
    pub crawl_tag_fg: T,
    pub crawl_edge: T,
}

pub type ToneColors = Slots<Rgba>;
pub type SlotOverrides = Slots<Option<Rgba>>;

impl SlotOverrides {
    /// (label, getter) list used by the UI to show each overridable slot.
    pub fn fields_mut(&mut self) -> Vec<(&'static str, &mut Option<Rgba>)> {
        vec![
            ("Tab background", &mut self.tab_bg),
            ("Tab text", &mut self.tab_fg),
            ("Tab edge", &mut self.tab_edge),
            ("Panel background", &mut self.panel_bg),
            ("Panel text", &mut self.panel_fg),
            ("Panel edge", &mut self.panel_edge),
            ("Wipe bar", &mut self.wipe),
            ("Wipe bar edge", &mut self.wipe_edge),
            ("Byline divider", &mut self.byline_divider),
            ("Active speaker background", &mut self.speaker_active_bg),
            ("Active speaker text", &mut self.speaker_active_fg),
            ("Speaker divider", &mut self.speaker_divider),
            ("Location background", &mut self.location_bg),
            ("Location text", &mut self.location_fg),
            ("Bug tag background", &mut self.bug_tag_bg),
            ("Bug tag text", &mut self.bug_tag_fg),
            ("Bug tag edge", &mut self.bug_tag_edge),
            ("Bug box background", &mut self.bug_box_bg),
            ("Bug box edge", &mut self.bug_box_edge),
            ("Bug info text", &mut self.bug_info_fg),
            ("Logo chip background", &mut self.logo_chip_bg),
            ("Logo chip text", &mut self.logo_chip_fg),
            ("Crawl background", &mut self.crawl_bg),
            ("Crawl text", &mut self.crawl_fg),
            ("Crawl separator", &mut self.crawl_separator),
            ("Crawl tag background", &mut self.crawl_tag_bg),
            ("Crawl tag text", &mut self.crawl_tag_fg),
            ("Crawl edge", &mut self.crawl_edge),
        ]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub margin_x: f32,
    pub margin_bottom: f32,
    /// Multiplies every size (1.0 = design size).
    pub scale: f32,
    /// Vertical gap between the header row and the crawl.
    pub row_gap: f32,
    /// Horizontal gap between header and bug, and between crawl and its tag.
    pub column_gap: f32,
    pub radius: f32,
    pub edges: bool,
    /// Bottom edge thickness on panels, bug box and crawl.
    pub edge_px: f32,
    /// Top edge thickness on tabs.
    pub tab_edge_px: f32,
    pub uppercase: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            margin_x: 96.0,
            margin_bottom: 46.0,
            scale: 1.0,
            row_gap: 9.0,
            column_gap: 12.0,
            radius: 0.0,
            edges: true,
            edge_px: 5.0,
            tab_edge_px: 3.0,
            uppercase: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HeaderStyle {
    pub tab: TextStyle,
    pub tab_height: f32,
    pub tab_pad_x: f32,
    pub tab_max_width: f32,
    pub panel_min_height: f32,
    pub panel_pad_x: f32,
    pub headline: TextStyle,
    /// Smallest size auto-fit may use.
    pub headline_min: f32,
    /// Size steps tried (as offsets below `headline.size`) for one line, then two.
    pub fit_steps_one: Vec<f32>,
    pub fit_steps_two: Vec<f32>,
    /// Extra reduction applied to the headline when a subline is present.
    pub with_sub_reduction: f32,
    pub sub: TextStyle,
    pub byline_name: TextStyle,
    pub byline_role: TextStyle,
    pub chip: TextStyle,
    pub speaker_name: TextStyle,
    pub speaker_role: TextStyle,
    pub speaker_pad_x: f32,
    pub speaker_divider_px: f32,
    pub equalizer: bool,
    pub location_width: f32,
    pub location_label: TextStyle,
    pub location: TextStyle,
}

impl Default for HeaderStyle {
    fn default() -> Self {
        let oswald = FontSpec::new("Oswald", 600);
        let body = FontSpec::new("Roboto Condensed", 700);
        Self {
            tab: TextStyle::new(body.clone(), 26.0, 0.03),
            tab_height: 45.0,
            tab_pad_x: 21.0,
            tab_max_width: 640.0,
            panel_min_height: 120.0,
            panel_pad_x: 27.0,
            headline: TextStyle::new(oswald.clone(), 56.0, -0.005),
            headline_min: 24.0,
            fit_steps_one: vec![0.0, 6.0, 12.0],
            fit_steps_two: vec![8.0, 14.0],
            with_sub_reduction: 12.0,
            sub: TextStyle::new(body.with_weight(500), 28.0, 0.02),
            byline_name: TextStyle::new(body.clone(), 28.0, 0.0),
            byline_role: TextStyle::new(body.with_weight(500), 28.0, 0.0),
            chip: TextStyle::new(oswald.clone(), 21.0, 0.0),
            speaker_name: TextStyle::new(oswald.clone(), 56.0, 0.0),
            speaker_role: TextStyle::new(body.clone(), 26.0, 0.02),
            speaker_pad_x: 30.0,
            speaker_divider_px: 4.0,
            equalizer: true,
            location_width: 440.0,
            location_label: TextStyle::new(body, 20.0, 0.12),
            location: TextStyle::new(oswald, 28.0, 0.0),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BugStyle {
    pub width: f32,
    pub tag_height: f32,
    pub tag: TextStyle,
    pub box_height: f32,
    pub logo_size: f32,
    /// Logo size when the info line is hidden.
    pub logo_size_alone: f32,
    pub logo_text: TextStyle,
    pub info: TextStyle,
    pub info_row_height: f32,
    /// Seconds each info entry stays up.
    pub info_seconds: f32,
    pub info_roll_seconds: f32,
    pub info_ease: Easing,
    pub pulse_seconds: f32,
    pub pulse_min_opacity: f32,
    pub pulse_dot: f32,
}

impl Default for BugStyle {
    fn default() -> Self {
        let body = FontSpec::new("Roboto Condensed", 700);
        Self {
            width: 180.0,
            tag_height: 45.0,
            tag: TextStyle::new(body.clone(), 27.0, 0.08),
            box_height: 120.0,
            logo_size: 76.0,
            logo_size_alone: 96.0,
            logo_text: TextStyle::new(FontSpec::new("Oswald", 600), 32.0, 0.04),
            info: TextStyle::new(body, 20.0, 0.0),
            info_row_height: 24.0,
            info_seconds: 3.2,
            info_roll_seconds: 0.5,
            info_ease: Easing::bezier(0.6, 0.0, 0.2, 1.0),
            pulse_seconds: 2.4,
            pulse_min_opacity: 0.35,
            pulse_dot: 12.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeparatorShape {
    #[default]
    Square,
    Circle,
    Diamond,
    Bar,
    None,
}

impl SeparatorShape {
    pub const ALL: [SeparatorShape; 5] = [
        SeparatorShape::Square,
        SeparatorShape::Circle,
        SeparatorShape::Diamond,
        SeparatorShape::Bar,
        SeparatorShape::None,
    ];
    pub fn label(self) -> &'static str {
        match self {
            SeparatorShape::Square => "Square",
            SeparatorShape::Circle => "Circle",
            SeparatorShape::Diamond => "Diamond",
            SeparatorShape::Bar => "Bar",
            SeparatorShape::None => "None",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CrawlStyle {
    pub text: TextStyle,
    /// Bar height as a multiple of the text size.
    pub height_ratio: f32,
    /// Pixels per second on the reference canvas.
    pub speed: f32,
    /// Space on each side of a separator.
    pub item_gap: f32,
    pub separator: SeparatorShape,
    pub separator_size: f32,
    pub tag: TextStyle,
    pub tag_min_width: f32,
    pub tag_pad_x: f32,
    /// Scroll right-to-left (true) or left-to-right.
    pub leftward: bool,
}

impl Default for CrawlStyle {
    fn default() -> Self {
        let body = FontSpec::new("Roboto Condensed", 700);
        Self {
            text: TextStyle::new(body.clone(), 26.0, 0.02),
            height_ratio: 1.96,
            speed: 120.0,
            item_gap: 27.0,
            separator: SeparatorShape::Square,
            separator_size: 12.0,
            tag: TextStyle::new(body, 21.0, 0.06),
            tag_min_width: 180.0,
            tag_pad_x: 24.0,
            leftward: true,
        }
    }
}

// ---------------------------------------------------------------- motion

/// Properties animated by header transitions. Units:
/// - wipe_left / wipe_right / panel_clip: fraction of panel width inset from that side
/// - panel_x: fraction of panel width
/// - text_dy: reference pixels; tab_dy: fraction of tab height
/// - opacities: 0..=1
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HeaderAnim {
    pub wipe_left: Track<f32>,
    pub wipe_right: Track<f32>,
    pub panel_clip: Track<f32>,
    pub panel_x: Track<f32>,
    pub panel_opacity: Track<f32>,
    pub text_opacity: Track<f32>,
    pub text_dy: Track<f32>,
    pub tab_dy: Track<f32>,
}

/// One sampled header pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeaderPose {
    pub wipe_left: f32,
    pub wipe_right: f32,
    pub panel_clip: f32,
    pub panel_x: f32,
    pub panel_opacity: f32,
    pub text_opacity: f32,
    pub text_dy: f32,
    pub tab_dy: f32,
}

impl HeaderPose {
    /// Fully on screen with the wipe bar hidden.
    pub const SHOWN: HeaderPose = HeaderPose {
        wipe_left: 1.0,
        wipe_right: 0.0,
        panel_clip: 0.0,
        panel_x: 0.0,
        panel_opacity: 1.0,
        text_opacity: 1.0,
        text_dy: 0.0,
        tab_dy: 0.0,
    };
}

impl HeaderAnim {
    pub fn duration(&self) -> f64 {
        [
            &self.wipe_left,
            &self.wipe_right,
            &self.panel_clip,
            &self.panel_x,
            &self.panel_opacity,
            &self.text_opacity,
            &self.text_dy,
            &self.tab_dy,
        ]
        .iter()
        .map(|t| t.end())
        .fold(0.0, f64::max)
    }

    pub fn sample(&self, t: f64) -> HeaderPose {
        let s = HeaderPose::SHOWN;
        HeaderPose {
            wipe_left: self.wipe_left.sample_or(t, s.wipe_left),
            wipe_right: self.wipe_right.sample_or(t, s.wipe_right),
            panel_clip: self.panel_clip.sample_or(t, s.panel_clip),
            panel_x: self.panel_x.sample_or(t, s.panel_x),
            panel_opacity: self.panel_opacity.sample_or(t, s.panel_opacity),
            text_opacity: self.text_opacity.sample_or(t, s.text_opacity),
            text_dy: self.text_dy.sample_or(t, s.text_dy),
            tab_dy: self.tab_dy.sample_or(t, s.tab_dy),
        }
    }

    /// (label, track) pairs for the timeline/curve editor.
    pub fn tracks_mut(&mut self) -> [(&'static str, &mut Track<f32>); 8] {
        [
            ("Wipe left inset", &mut self.wipe_left),
            ("Wipe right inset", &mut self.wipe_right),
            ("Panel reveal (right inset)", &mut self.panel_clip),
            ("Panel X", &mut self.panel_x),
            ("Panel opacity", &mut self.panel_opacity),
            ("Text opacity", &mut self.text_opacity),
            ("Text Y offset", &mut self.text_dy),
            ("Tab Y offset", &mut self.tab_dy),
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionStyle {
    #[default]
    Wipe,
    Slide,
    Fade,
    Cut,
    /// Keyframes edited by hand.
    Custom,
}

impl TransitionStyle {
    pub const PRESETS: [TransitionStyle; 4] =
        [TransitionStyle::Wipe, TransitionStyle::Slide, TransitionStyle::Fade, TransitionStyle::Cut];
    pub fn label(self) -> &'static str {
        match self {
            TransitionStyle::Wipe => "Wipe",
            TransitionStyle::Slide => "Slide",
            TransitionStyle::Fade => "Fade",
            TransitionStyle::Cut => "Cut",
            TransitionStyle::Custom => "Custom",
        }
    }

    /// Keyframes for (enter, exit). Values ported from the original CSS.
    pub fn tracks(self) -> (HeaderAnim, HeaderAnim) {
        let k = |t: f64, v: f32, e: Easing| Key::new(t, v, e);
        let lin = Easing::Linear;
        let hold = Easing::Hold;
        let wipe_in = Easing::bezier(0.7, 0.0, 0.2, 1.0);
        let pop = Easing::bezier(0.2, 0.8, 0.2, 1.0);
        let out = Easing::bezier(0.6, 0.0, 0.8, 0.4);
        let tab_in = Track::new(vec![k(0.0, 1.05, hold), k(0.315, 1.05, pop), k(0.9, 0.0, lin)]);
        let tab_out = Track::new(vec![k(0.0, 0.0, out), k(0.45, 1.05, lin)]);
        match self {
            TransitionStyle::Wipe | TransitionStyle::Custom => {
                let enter = HeaderAnim {
                    wipe_right: Track::new(vec![k(0.0, 1.0, wipe_in), k(0.378, 0.0, lin)]),
                    wipe_left: Track::new(vec![k(0.0, 0.0, hold), k(0.378, 0.0, wipe_in), k(0.9, 1.0, lin)]),
                    panel_clip: Track::new(vec![k(0.0, 1.0, hold), k(0.378, 1.0, lin), k(0.3825, 0.0, lin)]),
                    text_opacity: Track::new(vec![k(0.0, 0.0, hold), k(0.432, 0.0, pop), k(0.9, 1.0, lin)]),
                    text_dy: Track::new(vec![k(0.0, 18.0, hold), k(0.432, 18.0, pop), k(0.9, 0.0, lin)]),
                    tab_dy: tab_in,
                    ..Default::default()
                };
                let exit = HeaderAnim {
                    wipe_left: Track::constant(0.0),
                    wipe_right: Track::new(vec![
                        k(0.0, 1.0, wipe_in),
                        k(0.36, 0.0, hold),
                        k(0.44, 0.0, wipe_in),
                        k(0.8, 1.0, lin),
                    ]),
                    panel_clip: Track::new(vec![k(0.0, 0.0, hold), k(0.36, 0.0, lin), k(0.364, 1.0, lin)]),
                    tab_dy: tab_out,
                    ..Default::default()
                };
                (enter, exit)
            }
            TransitionStyle::Slide => {
                let enter = HeaderAnim {
                    panel_x: Track::new(vec![k(0.0, -1.05, pop), k(0.7, 0.0, lin)]),
                    text_opacity: Track::new(vec![k(0.0, 0.0, hold), k(0.2, 0.0, pop), k(0.8, 1.0, lin)]),
                    text_dy: Track::new(vec![k(0.0, 14.0, hold), k(0.2, 14.0, pop), k(0.8, 0.0, lin)]),
                    tab_dy: tab_in,
                    ..Default::default()
                };
                let exit = HeaderAnim {
                    panel_x: Track::new(vec![k(0.0, 0.0, out), k(0.5, -1.05, lin)]),
                    tab_dy: tab_out,
                    ..Default::default()
                };
                (enter, exit)
            }
            TransitionStyle::Fade => {
                let ease = Easing::EASE;
                let enter = HeaderAnim {
                    panel_opacity: Track::new(vec![k(0.0, 0.0, ease), k(0.6, 1.0, lin)]),
                    text_opacity: Track::new(vec![k(0.0, 0.0, hold), k(0.2, 0.0, pop), k(0.8, 1.0, lin)]),
                    text_dy: Track::new(vec![k(0.0, 14.0, hold), k(0.2, 14.0, pop), k(0.8, 0.0, lin)]),
                    tab_dy: tab_in,
                    ..Default::default()
                };
                let exit = HeaderAnim {
                    panel_opacity: Track::new(vec![k(0.0, 1.0, ease), k(0.5, 0.0, lin)]),
                    tab_dy: tab_out,
                    ..Default::default()
                };
                (enter, exit)
            }
            TransitionStyle::Cut => {
                let enter = HeaderAnim { panel_opacity: Track::constant(1.0), ..Default::default() };
                let exit = HeaderAnim {
                    panel_opacity: Track::new(vec![k(0.0, 1.0, hold), k(1.0 / 60.0, 0.0, lin)]),
                    tab_dy: Track::new(vec![k(0.0, 0.0, hold), k(1.0 / 60.0, 1.05, lin)]),
                    ..Default::default()
                };
                (enter, exit)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Playback {
    /// Cycle through the queue: enter, hold, exit, next.
    #[default]
    Loop,
    /// Enter once and stay up.
    Once,
    /// Always fully shown (no animation).
    Static,
    /// Header never shown.
    Hidden,
}

impl Playback {
    pub const ALL: [Playback; 4] = [Playback::Loop, Playback::Once, Playback::Static, Playback::Hidden];
    pub fn label(self) -> &'static str {
        match self {
            Playback::Loop => "Loop queue",
            Playback::Once => "Enter once",
            Playback::Static => "Static",
            Playback::Hidden => "Hidden",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Motion {
    pub style: TransitionStyle,
    pub enter: HeaderAnim,
    pub exit: HeaderAnim,
    pub playback: Playback,
    /// Seconds each headline stays up after entering.
    pub hold_seconds: f32,
    /// Pause between one item's exit and the next item's enter.
    pub gap_seconds: f32,
    pub speaker_cycle_seconds: f32,
    pub speaker_fade_seconds: f32,
    /// Fade time for bug / crawl when they appear, disappear or change content.
    pub component_fade_seconds: f32,
    pub eq_seconds: f32,
}

impl Default for Motion {
    fn default() -> Self {
        let (enter, exit) = TransitionStyle::Wipe.tracks();
        Self {
            style: TransitionStyle::Wipe,
            enter,
            exit,
            playback: Playback::Loop,
            hold_seconds: 8.0,
            gap_seconds: 0.5,
            speaker_cycle_seconds: 3.2,
            speaker_fade_seconds: 0.4,
            component_fade_seconds: 0.4,
            eq_seconds: 0.9,
        }
    }
}

impl Motion {
    pub fn apply_style(&mut self, style: TransitionStyle) {
        if style != TransitionStyle::Custom {
            let (e, x) = style.tracks();
            self.enter = e;
            self.exit = x;
        }
        self.style = style;
    }
}

// ---------------------------------------------------------------- logo

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BuiltinLogo {
    /// Radial gradient stops (offset 0..=1, color).
    pub gradient: Vec<(f32, Rgba)>,
    pub letters: Rgba,
    pub shadow: Rgba,
    pub shadow_opacity: f32,
    pub show_season: bool,
    pub season_text: String,
    pub season_font: FontSpec,
}

impl Default for BuiltinLogo {
    fn default() -> Self {
        let c = |h: &str| h.parse::<Rgba>().unwrap_or(Rgba::BLACK);
        Self {
            gradient: vec![
                (0.218, c("#1e9cd7")),
                (0.375, c("#1895d2")),
                (0.599, c("#0a82c6")),
                (0.723, c("#0075be")),
                (0.797, c("#006aad")),
                (0.902, c("#005e9c")),
                (0.981, c("#005b97")),
            ],
            letters: Rgba::WHITE,
            shadow: Rgba::BLACK,
            shadow_opacity: 0.5,
            show_season: true,
            season_text: "SEASON 25".into(),
            season_font: FontSpec::new("Fredoka", 700),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LogoSource {
    Builtin(BuiltinLogo),
    /// SVG markup stored in the project.
    Svg {
        name: String,
        data: String,
    },
    /// PNG/JPEG stored in the project as base64.
    Image {
        name: String,
        base64: String,
    },
}

impl Default for LogoSource {
    fn default() -> Self {
        LogoSource::Builtin(BuiltinLogo::default())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Logo {
    pub source: LogoSource,
    /// Text used by the "text" logo mode and the byline chip.
    pub chip_text: String,
}

impl Default for Logo {
    fn default() -> Self {
        Self { source: LogoSource::default(), chip_text: "NTV".into() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub name: String,
    pub palette: Palette,
    pub overrides: SlotOverrides,
    pub layout: Layout,
    pub header: HeaderStyle,
    pub bug: BugStyle,
    pub crawl: CrawlStyle,
    pub motion: Motion,
    pub logo: Logo,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            name: "NTV".into(),
            palette: Palette::default(),
            overrides: SlotOverrides::default(),
            layout: Layout::default(),
            header: HeaderStyle::default(),
            bug: BugStyle::default(),
            crawl: CrawlStyle::default(),
            motion: Motion::default(),
            logo: Logo::default(),
        }
    }
}

impl Theme {
    /// Resolves every color slot for a tone, then applies overrides.
    pub fn colors(&self, tone: Tone) -> ToneColors {
        let Palette { primary: p, secondary: s, light: l, .. } = self.palette;
        let (tab_bg, tab_fg, tab_edge, panel_bg, panel_fg, wipe, wipe_edge) = match tone {
            Tone::Standard => (p, l, s, l, p, p, s),
            Tone::Inverted => (l, p, p, p, l, s, l),
            Tone::Silver => (p, l, s, s, p, p, l),
        };
        let edges = self.layout.edges;
        let e = |c: Rgba| if edges { c } else { Rgba::TRANSPARENT };
        let mut c = ToneColors {
            tab_bg,
            tab_fg,
            tab_edge: e(tab_edge),
            panel_bg,
            panel_fg,
            panel_edge: e(s),
            wipe,
            wipe_edge: if edges { wipe_edge } else { wipe },
            byline_divider: s,
            speaker_active_bg: panel_fg,
            speaker_active_fg: panel_bg,
            speaker_divider: s,
            location_bg: s,
            location_fg: p,
            bug_tag_bg: p,
            bug_tag_fg: l,
            bug_tag_edge: e(s),
            bug_box_bg: l,
            bug_box_edge: e(s),
            bug_info_fg: p,
            logo_chip_bg: p,
            logo_chip_fg: l,
            crawl_bg: p,
            crawl_fg: l,
            crawl_separator: s,
            crawl_tag_bg: s,
            crawl_tag_fg: p,
            crawl_edge: e(s),
        };
        let o = &self.overrides;
        macro_rules! apply {
            ($($f:ident),*) => { $( if let Some(v) = o.$f { c.$f = v; } )* };
        }
        apply!(
            tab_bg,
            tab_fg,
            tab_edge,
            panel_bg,
            panel_fg,
            panel_edge,
            wipe,
            wipe_edge,
            byline_divider,
            speaker_active_bg,
            speaker_active_fg,
            speaker_divider,
            location_bg,
            location_fg,
            bug_tag_bg,
            bug_tag_fg,
            bug_tag_edge,
            bug_box_bg,
            bug_box_edge,
            bug_info_fg,
            logo_chip_bg,
            logo_chip_fg,
            crawl_bg,
            crawl_fg,
            crawl_separator,
            crawl_tag_bg,
            crawl_tag_fg,
            crawl_edge
        );
        c
    }

    /// Every font family referenced by the theme (for preloading).
    pub fn font_families(&self) -> Vec<FontSpec> {
        let h = &self.header;
        let mut v = vec![
            h.tab.font.clone(),
            h.headline.font.clone(),
            h.sub.font.clone(),
            h.byline_name.font.clone(),
            h.byline_role.font.clone(),
            h.chip.font.clone(),
            h.speaker_name.font.clone(),
            h.speaker_role.font.clone(),
            h.location_label.font.clone(),
            h.location.font.clone(),
            self.bug.tag.font.clone(),
            self.bug.logo_text.font.clone(),
            self.bug.info.font.clone(),
            self.crawl.text.font.clone(),
            self.crawl.tag.font.clone(),
        ];
        if let LogoSource::Builtin(b) = &self.logo.source {
            v.push(b.season_font.clone());
        }
        v.sort_by(|a, b| (&a.family, a.weight, a.italic).cmp(&(&b.family, b.weight, b.italic)));
        v.dedup();
        v
    }

    /// Clamps sizes, durations and counts to sane ranges so hostile or corrupt
    /// project files cannot produce NaNs, zero-size layers or runaway loops.
    pub fn sanitize(&mut self) {
        fn c(v: &mut f32, lo: f32, hi: f32, d: f32) {
            if !v.is_finite() {
                *v = d;
            }
            *v = v.clamp(lo, hi);
        }
        fn ts(t: &mut TextStyle) {
            c(&mut t.size, 1.0, 1000.0, 26.0);
            c(&mut t.tracking, -1.0, 2.0, 0.0);
            c(&mut t.line_height, 0.5, 4.0, 1.1);
            t.font.weight = t.font.weight.clamp(1, 1000);
            if t.font.family.len() > 200 {
                t.font.family.truncate(200);
            }
        }
        let l = &mut self.layout;
        c(&mut l.margin_x, -4000.0, 4000.0, 96.0);
        c(&mut l.margin_bottom, -4000.0, 4000.0, 46.0);
        c(&mut l.scale, 0.05, 20.0, 1.0);
        c(&mut l.row_gap, -500.0, 500.0, 9.0);
        c(&mut l.column_gap, -500.0, 500.0, 12.0);
        c(&mut l.radius, 0.0, 500.0, 0.0);
        c(&mut l.edge_px, 0.0, 100.0, 5.0);
        c(&mut l.tab_edge_px, 0.0, 100.0, 3.0);
        let h = &mut self.header;
        for t in [
            &mut h.tab,
            &mut h.headline,
            &mut h.sub,
            &mut h.byline_name,
            &mut h.byline_role,
            &mut h.chip,
            &mut h.speaker_name,
            &mut h.speaker_role,
            &mut h.location_label,
            &mut h.location,
        ] {
            ts(t);
        }
        c(&mut h.tab_height, 1.0, 1000.0, 45.0);
        c(&mut h.tab_pad_x, 0.0, 500.0, 21.0);
        c(&mut h.tab_max_width, 10.0, 8000.0, 640.0);
        c(&mut h.panel_min_height, 1.0, 2000.0, 120.0);
        c(&mut h.panel_pad_x, 0.0, 1000.0, 27.0);
        c(&mut h.headline_min, 1.0, 1000.0, 24.0);
        c(&mut h.with_sub_reduction, -500.0, 500.0, 12.0);
        c(&mut h.speaker_pad_x, 0.0, 1000.0, 30.0);
        c(&mut h.speaker_divider_px, 0.0, 100.0, 4.0);
        c(&mut h.location_width, 0.0, 8000.0, 440.0);
        for v in h.fit_steps_one.iter_mut().chain(h.fit_steps_two.iter_mut()) {
            c(v, -500.0, 500.0, 0.0);
        }
        h.fit_steps_one.truncate(16);
        h.fit_steps_two.truncate(16);
        if h.fit_steps_one.is_empty() {
            h.fit_steps_one.push(0.0);
        }
        let b = &mut self.bug;
        for t in [&mut b.tag, &mut b.logo_text, &mut b.info] {
            ts(t);
        }
        c(&mut b.width, 1.0, 4000.0, 180.0);
        c(&mut b.tag_height, 0.0, 1000.0, 45.0);
        c(&mut b.box_height, 0.0, 2000.0, 120.0);
        c(&mut b.logo_size, 0.0, 2000.0, 76.0);
        c(&mut b.logo_size_alone, 0.0, 2000.0, 96.0);
        c(&mut b.info_row_height, 1.0, 500.0, 24.0);
        c(&mut b.info_seconds, 0.1, 3600.0, 3.2);
        c(&mut b.info_roll_seconds, 0.0, 60.0, 0.5);
        c(&mut b.pulse_seconds, 0.05, 60.0, 2.4);
        c(&mut b.pulse_min_opacity, 0.0, 1.0, 0.35);
        c(&mut b.pulse_dot, 0.0, 200.0, 12.0);
        b.info_ease = b.info_ease.sanitized();
        let cr = &mut self.crawl;
        ts(&mut cr.text);
        ts(&mut cr.tag);
        c(&mut cr.height_ratio, 0.5, 10.0, 1.96);
        c(&mut cr.speed, 0.0, 20_000.0, 120.0);
        c(&mut cr.item_gap, 0.0, 2000.0, 27.0);
        c(&mut cr.separator_size, 0.0, 500.0, 12.0);
        c(&mut cr.tag_min_width, 0.0, 4000.0, 180.0);
        c(&mut cr.tag_pad_x, 0.0, 1000.0, 24.0);
        let m = &mut self.motion;
        c(&mut m.hold_seconds, 0.0, 86_400.0, 8.0);
        c(&mut m.gap_seconds, 0.0, 3600.0, 0.5);
        c(&mut m.speaker_cycle_seconds, 0.1, 3600.0, 3.2);
        c(&mut m.speaker_fade_seconds, 0.0, 60.0, 0.4);
        c(&mut m.component_fade_seconds, 0.0, 60.0, 0.4);
        c(&mut m.eq_seconds, 0.05, 60.0, 0.9);
        for anim in [&mut m.enter, &mut m.exit] {
            for (_, tr) in anim.tracks_mut() {
                let keys: Vec<Key<f32>> = tr
                    .keys()
                    .iter()
                    .filter(|k| k.v.is_finite() && k.t >= 0.0 && k.t <= 600.0)
                    .take(1000)
                    .map(|k| Key::new(k.t, k.v.clamp(-1e4, 1e4), k.ease.sanitized()))
                    .collect();
                *tr = Track::new(keys);
            }
        }
        if let LogoSource::Builtin(bl) = &mut self.logo.source {
            bl.gradient.retain(|(o, _)| o.is_finite());
            bl.gradient.truncate(64);
            for (o, _) in bl.gradient.iter_mut() {
                *o = o.clamp(0.0, 1.0);
            }
            c(&mut bl.shadow_opacity, 0.0, 1.0, 0.5);
        }
    }
}

// ---------------------------------------------------------------- configurations

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeaderMode {
    #[default]
    Headline,
    Speakers,
    /// Tab only (e.g. "Sponsor message").
    Chip,
    None,
}

impl HeaderMode {
    pub const ALL: [HeaderMode; 4] = [HeaderMode::Headline, HeaderMode::Speakers, HeaderMode::Chip, HeaderMode::None];
    pub fn label(self) -> &'static str {
        match self {
            HeaderMode::Headline => "Headlines",
            HeaderMode::Speakers => "Speakers",
            HeaderMode::Chip => "Tab only",
            HeaderMode::None => "None",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "mode", content = "index")]
pub enum ActiveSpeaker {
    #[default]
    Cycle,
    /// Zero-based index.
    Fixed(u8),
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogoMode {
    #[default]
    Badge,
    Text,
    None,
}

impl LogoMode {
    pub const ALL: [LogoMode; 3] = [LogoMode::Badge, LogoMode::Text, LogoMode::None];
    pub fn label(self) -> &'static str {
        match self {
            LogoMode::Badge => "Logo",
            LogoMode::Text => "Text",
            LogoMode::None => "None",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BugConfig {
    pub show: bool,
    pub tag: String,
    pub show_tag: bool,
    pub pulse: bool,
    pub logo: LogoMode,
    /// One entry per line.
    pub info: String,
}

impl Default for BugConfig {
    fn default() -> Self {
        Self { show: true, tag: "LIVE".into(), show_tag: true, pulse: true, logo: LogoMode::Badge, info: String::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CrawlConfig {
    pub show: bool,
    /// One item per line.
    pub items: String,
    /// Right-hand tag text (empty hides the tag).
    pub tag: String,
}

impl Default for CrawlConfig {
    fn default() -> Self {
        Self { show: true, items: String::new(), tag: "NORTHWOOD TV".into() }
    }
}

/// A named on-air look: what the header shows and which components are up.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Configuration {
    pub id: String,
    pub name: String,
    pub mode: HeaderMode,
    pub tone: Tone,
    /// Default tab text for lines that don't set one.
    pub tab: String,
    /// Headline queue, one story per line: `Tab | Headline | Subline`.
    pub queue: String,
    /// One per line: `Name | Role` (max 4).
    pub speakers: String,
    pub active_speaker: ActiveSpeaker,
    pub location: String,
    pub location_label: String,
    pub sub_style: SubStyle,
    pub bug: BugConfig,
    pub crawl: CrawlConfig,
    /// Overrides the theme hold time for this configuration.
    pub hold_seconds: Option<f32>,
    /// Label shown on the preview background only.
    pub preview_label: String,
}

impl Default for Configuration {
    fn default() -> Self {
        Self {
            id: "custom".into(),
            name: "Custom".into(),
            mode: HeaderMode::Headline,
            tone: Tone::Standard,
            tab: "News".into(),
            queue: String::new(),
            speakers: String::new(),
            active_speaker: ActiveSpeaker::Cycle,
            location: String::new(),
            location_label: "Live on location".into(),
            sub_style: SubStyle::Auto,
            bug: BugConfig::default(),
            crawl: CrawlConfig::default(),
            hold_seconds: None,
            preview_label: "PROGRAM VIDEO".into(),
        }
    }
}

// ---------------------------------------------------------------- timeline

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Segment {
    /// Configuration id.
    pub config: String,
    /// Seconds. Estimated when the real switch time isn't known yet.
    pub duration: f64,
    pub note: String,
}

impl Default for Segment {
    fn default() -> Self {
        Self { config: "general".into(), duration: 30.0, note: String::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rundown {
    pub segments: Vec<Segment>,
    /// Animate bug and crawl in at the start of the timeline.
    pub intro: bool,
    /// Animate everything out after the last segment.
    pub outro: bool,
}

impl Default for Rundown {
    fn default() -> Self {
        Self { segments: vec![Segment::default()], intro: true, outro: false }
    }
}

impl Rundown {
    pub fn total_seconds(&self) -> f64 {
        self.segments.iter().map(|s| s.duration.max(0.0)).sum()
    }
}

/// Global properties that user keyframes can drive (on top of the theme).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Prop {
    HeaderX,
    HeaderY,
    HeaderOpacity,
    BugX,
    BugY,
    BugOpacity,
    CrawlX,
    CrawlY,
    CrawlOpacity,
    MasterOpacity,
    MasterScale,
}

impl Prop {
    pub const ALL: [Prop; 11] = [
        Prop::HeaderX,
        Prop::HeaderY,
        Prop::HeaderOpacity,
        Prop::BugX,
        Prop::BugY,
        Prop::BugOpacity,
        Prop::CrawlX,
        Prop::CrawlY,
        Prop::CrawlOpacity,
        Prop::MasterOpacity,
        Prop::MasterScale,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Prop::HeaderX => "Header X",
            Prop::HeaderY => "Header Y",
            Prop::HeaderOpacity => "Header opacity",
            Prop::BugX => "Bug X",
            Prop::BugY => "Bug Y",
            Prop::BugOpacity => "Bug opacity",
            Prop::CrawlX => "Crawl X",
            Prop::CrawlY => "Crawl Y",
            Prop::CrawlOpacity => "Crawl opacity",
            Prop::MasterOpacity => "Master opacity",
            Prop::MasterScale => "Master scale",
        }
    }
    pub fn default_value(self) -> f32 {
        match self {
            Prop::HeaderOpacity | Prop::BugOpacity | Prop::CrawlOpacity | Prop::MasterOpacity | Prop::MasterScale => {
                1.0
            }
            _ => 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PropertyTrack {
    pub prop: Prop,
    /// Absolute timeline seconds.
    pub track: Track<f32>,
}

// ---------------------------------------------------------------- export

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    #[default]
    ProRes4444,
    ProRes4444Xq,
    QtAnimation,
    PngSequence,
    Vp9Webm,
    H264,
    Hevc,
}

impl ExportFormat {
    pub const ALL: [ExportFormat; 7] = [
        ExportFormat::ProRes4444,
        ExportFormat::ProRes4444Xq,
        ExportFormat::QtAnimation,
        ExportFormat::PngSequence,
        ExportFormat::Vp9Webm,
        ExportFormat::H264,
        ExportFormat::Hevc,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::ProRes4444 => "Apple ProRes 4444 (.mov)",
            ExportFormat::ProRes4444Xq => "Apple ProRes 4444 XQ (.mov)",
            ExportFormat::QtAnimation => "QuickTime Animation (.mov)",
            ExportFormat::PngSequence => "PNG sequence",
            ExportFormat::Vp9Webm => "VP9 (.webm)",
            ExportFormat::H264 => "H.264 (.mp4)",
            ExportFormat::Hevc => "HEVC / H.265 (.mp4)",
        }
    }
    pub fn supports_alpha(self) -> bool {
        !matches!(self, ExportFormat::H264 | ExportFormat::Hevc)
    }
    pub fn uses_bitrate(self) -> bool {
        matches!(self, ExportFormat::Vp9Webm | ExportFormat::H264 | ExportFormat::Hevc)
    }
    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::ProRes4444 | ExportFormat::ProRes4444Xq | ExportFormat::QtAnimation => "mov",
            ExportFormat::PngSequence => "png",
            ExportFormat::Vp9Webm => "webm",
            ExportFormat::H264 | ExportFormat::Hevc => "mp4",
        }
    }
    pub fn needs_ffmpeg(self) -> bool {
        self != ExportFormat::PngSequence
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RateControl {
    #[default]
    Vbr,
    Cbr,
    /// Constant quality (CRF / CQ).
    Quality,
}

impl RateControl {
    pub const ALL: [RateControl; 3] = [RateControl::Vbr, RateControl::Cbr, RateControl::Quality];
    pub fn label(self) -> &'static str {
        match self {
            RateControl::Vbr => "VBR",
            RateControl::Cbr => "CBR",
            RateControl::Quality => "Constant quality",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipMode {
    /// One file for the whole timeline.
    #[default]
    Full,
    /// For each segment: an in clip, a seamless loop and an out clip.
    SegmentClips,
}

pub const RESOLUTION_PRESETS: [(&str, u32, u32); 10] = [
    ("HD 720p", 1280, 720),
    ("HD 1080p", 1920, 1080),
    ("QHD 1440p", 2560, 1440),
    ("UHD 4K", 3840, 2160),
    ("DCI 4K", 4096, 2160),
    ("UHD 8K", 7680, 4320),
    ("Vertical 1080×1920", 1080, 1920),
    ("Square 1080", 1080, 1080),
    ("SD NTSC square px", 720, 540),
    ("Vertical 720×1280", 720, 1280),
];

pub const MAX_DIMENSION: u32 = 8192;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportSettings {
    pub format: ExportFormat,
    pub width: u32,
    pub height: u32,
    pub rate: FrameRate,
    /// Total length in seconds.
    pub duration: f64,
    /// Start timecode written into the file (e.g. 01:00:00:00).
    pub start_timecode: String,
    pub bitrate_kbps: u32,
    pub max_bitrate_kbps: u32,
    pub rate_control: RateControl,
    /// 0..=51 for H.264/HEVC, 0..=63 for VP9. Lower is better.
    pub quality: u8,
    pub two_pass: bool,
    /// Keep transparency (ignored by formats without alpha).
    pub alpha: bool,
    /// Fill used when alpha is off or unsupported.
    pub background: Rgba,
    pub clip_mode: ClipMode,
    /// Export only this range (seconds) when set.
    pub range: Option<(f64, f64)>,
    /// File (or folder for PNG sequences).
    pub output: String,
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            format: ExportFormat::ProRes4444,
            width: 1920,
            height: 1080,
            rate: FrameRate::FPS_29_97_DF,
            duration: 30.0,
            start_timecode: "00:00:00;00".into(),
            bitrate_kbps: 20_000,
            max_bitrate_kbps: 30_000,
            rate_control: RateControl::Vbr,
            quality: 20,
            two_pass: false,
            alpha: true,
            background: Rgba::BLACK,
            clip_mode: ClipMode::Full,
            range: None,
            output: String::new(),
        }
    }
}

impl ExportSettings {
    pub fn frame_count(&self) -> u64 {
        self.rate.seconds_to_frames(self.duration)
    }

    pub fn effective_alpha(&self) -> bool {
        self.alpha && self.format.supports_alpha()
    }

    /// Returns a list of human-readable problems (empty = OK).
    pub fn validate(&self) -> Vec<String> {
        let mut v = Vec::new();
        if self.width == 0 || self.height == 0 {
            v.push("Width and height must be at least 1 pixel.".into());
        }
        if self.width > MAX_DIMENSION || self.height > MAX_DIMENSION {
            v.push(format!("Width and height are limited to {MAX_DIMENSION} pixels."));
        }
        let subsampled = matches!(self.format, ExportFormat::H264 | ExportFormat::Hevc | ExportFormat::Vp9Webm);
        if subsampled && (self.width % 2 == 1 || self.height % 2 == 1) {
            v.push("This codec needs even width and height.".into());
        }
        if !self.duration.is_finite() || self.duration <= 0.0 {
            v.push("Duration must be longer than zero.".into());
        }
        if self.frame_count() == 0 {
            v.push("Duration is shorter than one frame.".into());
        }
        if self.format.uses_bitrate() && self.rate_control != RateControl::Quality && self.bitrate_kbps == 0 {
            v.push("Bitrate must be above zero.".into());
        }
        if let Some((a, b)) = self.range
            && (!(a.is_finite() && b.is_finite()) || b <= a)
        {
            v.push("The in point must come before the out point.".into());
        }
        v
    }
}

// ---------------------------------------------------------------- project

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub format_version: u32,
    pub name: String,
    pub theme: Theme,
    pub configs: Vec<Configuration>,
    pub rundown: Rundown,
    pub tracks: Vec<PropertyTrack>,
    pub export: ExportSettings,
}

impl Default for Project {
    fn default() -> Self {
        crate::presets::ntv_project()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("this file isn't a ticker project: {0}")]
    Parse(#[from] serde_json::Error),
    #[error("this project was saved by a newer version (format {0}); update the app to open it")]
    TooNew(u32),
    #[error("the file is too large to be a project ({0} bytes)")]
    TooLarge(usize),
}

/// Projects over this size are rejected outright (embedded logos included).
pub const MAX_PROJECT_BYTES: usize = 64 * 1024 * 1024;

impl Project {
    pub fn config(&self, id: &str) -> Option<&Configuration> {
        self.configs.iter().find(|c| c.id == id)
    }

    pub fn config_index(&self, id: &str) -> Option<usize> {
        self.configs.iter().position(|c| c.id == id)
    }

    pub fn track(&self, prop: Prop) -> Option<&Track<f32>> {
        self.tracks.iter().find(|t| t.prop == prop).map(|t| &t.track)
    }

    pub fn prop(&self, prop: Prop, t: f64) -> f32 {
        self.track(prop).and_then(|tr| tr.sample(t)).unwrap_or(prop.default_value())
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("project serializes")
    }

    pub fn from_json(s: &str) -> Result<Project, ProjectError> {
        if s.len() > MAX_PROJECT_BYTES {
            return Err(ProjectError::TooLarge(s.len()));
        }
        let mut p: Project = serde_json::from_str(s)?;
        if p.format_version > FORMAT_VERSION {
            return Err(ProjectError::TooNew(p.format_version));
        }
        p.format_version = FORMAT_VERSION;
        p.sanitize();
        Ok(p)
    }

    /// Makes a loaded project safe to evaluate.
    pub fn sanitize(&mut self) {
        self.theme.sanitize();
        if self.configs.is_empty() {
            self.configs.push(Configuration::default());
        }
        self.configs.truncate(1000);
        // Unique, non-empty ids.
        let mut seen = std::collections::HashSet::new();
        for (i, c) in self.configs.iter_mut().enumerate() {
            if c.id.trim().is_empty() || !seen.insert(c.id.clone()) {
                c.id = format!("config-{}", i + 1);
                seen.insert(c.id.clone());
            }
            if let Some(h) = c.hold_seconds.as_mut() {
                if !h.is_finite() {
                    *h = 8.0;
                }
                *h = h.clamp(0.0, 86_400.0);
            }
        }
        self.rundown.segments.truncate(10_000);
        let first = self.configs[0].id.clone();
        for s in &mut self.rundown.segments {
            if !s.duration.is_finite() || s.duration < 0.0 {
                s.duration = 0.0;
            }
            s.duration = s.duration.min(86_400.0 * 7.0);
            if self.configs.iter().all(|c| c.id != s.config) {
                s.config = first.clone();
            }
        }
        if self.rundown.segments.is_empty() {
            self.rundown.segments.push(Segment { config: first, duration: 30.0, note: String::new() });
        }
        self.tracks.truncate(Prop::ALL.len() * 4);
        for pt in &mut self.tracks {
            let keys: Vec<Key<f32>> = pt
                .track
                .keys()
                .iter()
                .filter(|k| k.v.is_finite())
                .take(10_000)
                .map(|k| Key::new(k.t, k.v.clamp(-1e5, 1e5), k.ease.sanitized()))
                .collect();
            pt.track = Track::new(keys);
        }
        let e = &mut self.export;
        e.width = e.width.clamp(1, MAX_DIMENSION);
        e.height = e.height.clamp(1, MAX_DIMENSION);
        if !e.duration.is_finite() || e.duration <= 0.0 {
            e.duration = 30.0;
        }
        e.duration = e.duration.min(86_400.0 * 7.0);
        if FrameRate::new(e.rate.num, e.rate.den, e.rate.drop_frame).is_err() {
            e.rate = FrameRate::FPS_29_97_DF;
        }
    }
}
