//! The NTV theme and its configurations, ported from the original design.

use crate::model::*;

pub const CRAWL_GENERAL: &str = "Yearbook retake day is Thursday in the library before school
Student council candidate speeches Wednesday at lunch in the theater
Canned food drive wraps up Friday: drop off at the front office
Wednesday is a late-start day: first period begins at 9:15
Seniors: scholarship workshop Tuesday after school in room 214
Reminder: parking permits are required for all student drivers";

pub const CRAWL_SPORTS: &str = "Boys water polo takes down Fairview 11-8 in league play
Girls volleyball hosts Lakeside Thursday at 6 PM in the main gym
Cross country league finals Saturday morning at Heritage Park
Boys soccer fights to a 2-2 draw with Mesa Ridge
Swim and dive team sets a new school record in the 200 free
Spirit squad leads the pep rally before Friday night kickoff";

pub const CRAWL_EVENTS: &str = "Harvest craft fair returns Saturday from 10 AM to 4 PM at Community Park
City library hosts a free coding night for teens on Tuesday
Farmers market open Sundays through the end of November
Neighborhood cleanup volunteers meet Saturday at 8 AM by the fountain
Outdoor film night this Friday at dusk on the amphitheater lawn
Food truck festival comes to the Civic Center lot next weekend";

pub const CRAWL_LIFE: &str = "Club rush returns Tuesday at lunch: find your people on the quad
Winter service trip sign-ups open until the end of the month
Mental health awareness week kicks off Monday with daily activities
Art club gallery night Thursday at 6 PM in the cafeteria
Peer tutoring is now available every day after school in the library
Submit your photos to the yearbook by next Friday";

pub const INFO_GENERAL: &str = "TODAY 74°F\nBELL 3:05 PM\nLUNCH TACOS\nMIN. DAY WED";
pub const INFO_SPORTS: &str = "FB FRI 7 PM\nTENNIS W 9-4\nXC SAT 8 AM\nVBALL THU 6 PM";
pub const INFO_EVENTS: &str = "FALL FEST SAT\nMARKET SUN\nCODE NIGHT TUE\nCLEANUP 8 AM";
pub const INFO_LIFE: &str = "CLUB DAY TUE\nSIGN-UPS OPEN\nART NIGHT THU\nTUTORING OPEN";

fn base() -> Configuration {
    Configuration {
        id: "general".into(),
        name: "General".into(),
        mode: HeaderMode::Headline,
        tone: Tone::Standard,
        tab: "News".into(),
        queue: "Campus News | Student council approves new media center plan
Education | District unveils new student broadcast studio and invites families to an open house this Thursday evening
Community | Pumpkin patch stays open through the weekend | Jordan Reyes / Field Reporter
Sports | Girls tennis wins league opener 12-6"
            .into(),
        speakers: String::new(),
        active_speaker: ActiveSpeaker::Cycle,
        location: String::new(),
        location_label: "Live on location".into(),
        sub_style: crate::parse::SubStyle::Auto,
        bug: BugConfig {
            show: true,
            tag: "LIVE".into(),
            show_tag: true,
            pulse: true,
            logo: LogoMode::Badge,
            info: INFO_GENERAL.into(),
        },
        crawl: CrawlConfig { show: true, items: CRAWL_GENERAL.into(), tag: "NORTHWOOD TV".into() },
        hold_seconds: None,
        preview_label: "PROGRAM VIDEO".into(),
    }
}

fn mk(id: &str, name: &str, f: impl FnOnce(&mut Configuration)) -> Configuration {
    let mut c = base();
    c.id = id.into();
    c.name = name.into();
    f(&mut c);
    c
}

/// The built-in configurations, in the order the design lists them.
pub fn ntv_configs() -> Vec<Configuration> {
    vec![
        base(),
        mk("breaking", "Breaking", |c| {
            c.tone = Tone::Inverted;
            c.tab = "Breaking News".into();
            c.queue = "Breaking News | Power outage across campus: early dismissal at 12:30 PM
Weather Alert | Heavy rain expected this afternoon: lunch moves indoors and all outdoor practices are cancelled until further notice"
                .into();
        }),
        mk("no-header", "No header", |c| c.mode = HeaderMode::None),
        mk("segment", "Segment", |c| {
            c.tab = "Now playing".into();
            c.queue = "Now playing | Your Choice PSA | Public service announcement · 1:00
Now playing | Club Spotlight: Robotics Team | Life segment · 2:30
Now playing | Cheer Practice Challenge | Sports segment · 2:10"
                .into();
            c.bug.tag = "SEGMENT".into();
            c.bug.pulse = false;
            c.bug.info = INFO_LIFE.into();
            c.crawl.items = CRAWL_LIFE.into();
            c.preview_label = "PRERECORDED SEGMENT".into();
        }),
        mk("desk", "Desk", |c| {
            c.mode = HeaderMode::Speakers;
            c.tab = "Desk".into();
            c.speakers = "Devy | Desk Co-Host\nDalia | Desk Co-Host".into();
            c.preview_label = "DESK CAMERA".into();
        }),
        mk("sports", "Sports", |c| {
            c.mode = HeaderMode::Speakers;
            c.tab = "Sports".into();
            c.speakers = "Kelli | Sports Co-Host\nAlyssa | Sports Co-Host".into();
            c.bug.info = INFO_SPORTS.into();
            c.crawl.items = CRAWL_SPORTS.into();
            c.preview_label = "SPORTS CAMERA".into();
        }),
        mk("current-events", "Current events", |c| {
            c.mode = HeaderMode::Speakers;
            c.tab = "Current Events".into();
            c.speakers = "Alex | Current Events Host\nCierra | Current Events Host".into();
            c.bug.info = INFO_EVENTS.into();
            c.crawl.items = CRAWL_EVENTS.into();
            c.preview_label = "CURRENT EVENTS CAMERA".into();
        }),
        mk("life", "Life", |c| {
            c.mode = HeaderMode::Speakers;
            c.tab = "Life".into();
            c.speakers = "Ashley | Life Host".into();
            c.bug.info = INFO_LIFE.into();
            c.crawl.items = CRAWL_LIFE.into();
            c.preview_label = "LIFE CAMERA".into();
        }),
        mk("on-location", "Correspondent on location", |c| {
            c.mode = HeaderMode::Speakers;
            c.tab = "Current Events".into();
            c.speakers = "Cierra | Current Events Host".into();
            c.location = "Harvest Fest at Community Park".into();
            c.bug.info = INFO_EVENTS.into();
            c.crawl.items = CRAWL_EVENTS.into();
            c.preview_label = "FIELD CAMERA".into();
        }),
        mk("ad-break", "Ad break", |c| {
            c.mode = HeaderMode::Chip;
            c.tab = "Sponsor message".into();
            c.queue = String::new();
            c.bug.show_tag = false;
            c.bug.info = String::new();
            c.crawl.show = false;
            c.preview_label = "AD / SPONSOR VIDEO".into();
        }),
        mk("clean-feed", "Clean feed", |c| {
            c.mode = HeaderMode::None;
            c.bug.show_tag = false;
            c.bug.info = String::new();
            c.crawl.show = false;
            c.preview_label = "CLEAN FEED".into();
        }),
        mk("custom", "Custom", |c| {
            c.tab = "Tab".into();
            c.queue = "Tab | Your headline here | Optional subline".into();
        }),
    ]
}

pub fn ntv_theme() -> Theme {
    Theme::default()
}

/// A complete starter project: NTV theme, all configurations, and a short
/// sample rundown (general → correspondent → breaking).
pub fn ntv_project() -> Project {
    Project {
        format_version: FORMAT_VERSION,
        name: "Untitled".into(),
        theme: ntv_theme(),
        configs: ntv_configs(),
        rundown: Rundown {
            segments: vec![
                Segment { config: "general".into(), duration: 40.0, note: String::new() },
                Segment { config: "on-location".into(), duration: 30.0, note: String::new() },
                Segment { config: "breaking".into(), duration: 30.0, note: String::new() },
            ],
            intro: true,
            outro: true,
        },
        tracks: Vec::new(),
        export: ExportSettings { duration: 100.0, ..ExportSettings::default() },
    }
}
