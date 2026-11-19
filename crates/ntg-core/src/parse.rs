//! Parsers for the text boxes: headline queue, speakers, list fields.
//!
//! Formats (same as the original design):
//! - Headline queue, one story per line: `Tab | Headline | Subline`
//!   (`Headline` alone, or `Tab | Headline`, also work). A subline written as
//!   `Name / Role` becomes a byline.
//! - Speakers, one per line: `Name | Role`.
//! - Lists (crawl items, bug info): one entry per line, or separated by ` // `.

use serde::{Deserialize, Serialize};

/// Hard cap on entries read from any one text box, so pasted megabytes of
/// text cannot stall the UI.
pub const MAX_ENTRIES: usize = 5_000;
/// Hard cap on characters kept per entry.
pub const MAX_ENTRY_CHARS: usize = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubStyle {
    /// Byline if the subline contains " / ", plain text otherwise.
    #[default]
    Auto,
    Text,
    Byline,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct HeadlineItem {
    pub tab: String,
    pub head: String,
    pub sub: String,
    /// Set when the subline is shown as `Name | chip | Role`.
    pub byline: Option<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Speaker {
    pub name: String,
    pub role: String,
}

fn clip(s: &str) -> String {
    // Strip control characters (keep tabs as spaces) and cap length.
    s.chars()
        .map(|c| if c == '\t' { ' ' } else { c })
        .filter(|c| !c.is_control())
        .take(MAX_ENTRY_CHARS)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Splits a text box into trimmed, non-empty entries.
pub fn lines(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.split(['\n', '\r']) {
        for part in line.split(" // ") {
            let p = clip(part);
            if !p.is_empty() {
                out.push(p);
                if out.len() >= MAX_ENTRIES {
                    return out;
                }
            }
        }
    }
    out
}

/// Parses one queue line. `default_tab` is used when the line has no tab part
/// or the tab part is empty.
pub fn headline(line: &str, default_tab: &str, style: SubStyle) -> HeadlineItem {
    let parts: Vec<String> = line.split('|').map(clip).collect();
    let (tab, head, sub) = match parts.len() {
        0 | 1 => (default_tab.to_string(), parts.first().cloned().unwrap_or_default(), String::new()),
        2 => (parts[0].clone(), parts[1].clone(), String::new()),
        _ => (parts[0].clone(), parts[1].clone(), parts[2..].join(" | ")),
    };
    let tab = if tab.is_empty() { default_tab.to_string() } else { tab };
    let byline = match style {
        SubStyle::Text => None,
        SubStyle::Byline | SubStyle::Auto if !sub.is_empty() => {
            if let Some((n, r)) = sub.split_once(" / ") {
                Some((n.trim().to_string(), r.trim().to_string()))
            } else if style == SubStyle::Byline {
                match sub.split_once('/') {
                    Some((n, r)) => Some((n.trim().to_string(), r.trim().to_string())),
                    None => Some((sub.clone(), String::new())),
                }
            } else {
                None
            }
        }
        _ => None,
    };
    HeadlineItem { tab, head, sub, byline }
}

pub fn queue(text: &str, default_tab: &str, style: SubStyle) -> Vec<HeadlineItem> {
    lines(text).iter().map(|l| headline(l, default_tab, style)).collect()
}

/// Up to `max` speakers.
pub fn speakers(text: &str, max: usize) -> Vec<Speaker> {
    lines(text)
        .iter()
        .take(max)
        .map(|l| {
            let (name, role) = match l.split_once('|') {
                Some((n, r)) => (clip(n), r.split('|').map(clip).collect::<Vec<_>>().join(" | ")),
                None => (l.clone(), String::new()),
            };
            Speaker { name, role }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_splitting() {
        assert_eq!(lines("a\nb\r\n\n  c  "), vec!["a", "b", "c"]);
        assert_eq!(lines("one // two // three"), vec!["one", "two", "three"]);
        assert_eq!(lines("a//b"), vec!["a//b"]);
        assert!(lines("   \n\n  ").is_empty());
        assert_eq!(lines("x\u{0}y\u{7}z"), vec!["xyz"]);
    }

    #[test]
    fn headline_forms() {
        let h = headline("Just a headline", "News", SubStyle::Auto);
        assert_eq!((h.tab.as_str(), h.head.as_str(), h.sub.as_str()), ("News", "Just a headline", ""));
        let h = headline("Sports | Tennis wins 12-6", "News", SubStyle::Auto);
        assert_eq!((h.tab.as_str(), h.head.as_str()), ("Sports", "Tennis wins 12-6"));
        let h = headline("Community | Pumpkin patch open | Jordan Reyes / Field Reporter", "News", SubStyle::Auto);
        assert_eq!(h.byline, Some(("Jordan Reyes".into(), "Field Reporter".into())));
        let h = headline(" | Head | a | b", "News", SubStyle::Auto);
        assert_eq!(h.tab, "News");
        assert_eq!(h.sub, "a | b");
    }

    #[test]
    fn sub_style_forcing() {
        let t = headline("T | H | A / B", "", SubStyle::Text);
        assert!(t.byline.is_none());
        let b = headline("T | H | Alex", "", SubStyle::Byline);
        assert_eq!(b.byline, Some(("Alex".into(), "".into())));
        let b = headline("T | H | Alex/Host", "", SubStyle::Byline);
        assert_eq!(b.byline, Some(("Alex".into(), "Host".into())));
        // Dates like 10/12 should stay text in auto mode
        assert!(headline("T | H | Game on 10/12", "", SubStyle::Auto).byline.is_none());
    }

    #[test]
    fn pipes_only_and_empty() {
        let h = headline("|||", "News", SubStyle::Auto);
        assert_eq!(h.head, "");
        assert_eq!(headline("", "News", SubStyle::Auto).head, "");
    }

    #[test]
    fn speakers_cap() {
        let s = speakers("A | Host\nB\nC | x | y\nD\nE", 4);
        assert_eq!(s.len(), 4);
        assert_eq!(s[1].role, "");
        assert_eq!(s[2].role, "x | y");
    }

    #[test]
    fn caps_hold() {
        let big = "x\n".repeat(MAX_ENTRIES * 2);
        assert_eq!(lines(&big).len(), MAX_ENTRIES);
        let long = "y".repeat(MAX_ENTRY_CHARS * 3);
        assert_eq!(lines(&long)[0].chars().count(), MAX_ENTRY_CHARS);
    }
}
