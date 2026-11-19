//! Google Fonts catalog and downloader.
//!
//! The catalog is a snapshot bundled with the app (no API key needed). Files
//! come from the public CSS2 endpoint, which serves static TrueType instances
//! to clients that don't advertise WOFF2 support.

#[cfg(feature = "download")]
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const SNAPSHOT: &str = include_str!("../google-fonts.tsv");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub family: String,
    pub category: String,
    /// (weight, italic)
    pub styles: Vec<(u16, bool)>,
}

pub struct Catalog {
    pub entries: Vec<Entry>,
}

pub fn catalog() -> &'static Catalog {
    static CAT: OnceLock<Catalog> = OnceLock::new();
    CAT.get_or_init(|| Catalog::parse(SNAPSHOT))
}

impl Catalog {
    pub fn parse(text: &str) -> Catalog {
        let entries = text
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .filter_map(|l| {
                let mut it = l.split('\t');
                let family = it.next()?.trim().to_string();
                let category = it.next()?.trim().to_string();
                let styles = it
                    .next()?
                    .split(',')
                    .filter_map(|s| {
                        let s = s.trim();
                        let italic = s.ends_with('i');
                        s.trim_end_matches('i').parse::<u16>().ok().map(|w| (w, italic))
                    })
                    .collect::<Vec<_>>();
                (!family.is_empty() && !styles.is_empty()).then_some(Entry { family, category, styles })
            })
            .collect();
        Catalog { entries }
    }

    pub fn get(&self, family: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.family.eq_ignore_ascii_case(family))
    }

    /// Case-insensitive search: prefix matches first, then substring matches,
    /// each in popularity order.
    pub fn search(&self, query: &str, limit: usize) -> Vec<&Entry> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return self.entries.iter().take(limit).collect();
        }
        let mut prefix = Vec::new();
        let mut contains = Vec::new();
        for e in &self.entries {
            let name = e.family.to_lowercase();
            if name.starts_with(&q) {
                prefix.push(e);
            } else if name.contains(&q) {
                contains.push(e);
            }
        }
        prefix.extend(contains);
        prefix.truncate(limit);
        prefix
    }
}

#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("{0} isn't in the Google Fonts catalog")]
    UnknownFamily(String),
    #[error("no font cache folder is available on this system")]
    NoCacheDir,
    #[error("couldn't reach Google Fonts: {0}")]
    Network(String),
    #[error("Google Fonts returned no files for {0}")]
    Empty(String),
    #[error("couldn't save the font: {0}")]
    Io(#[from] std::io::Error),
}

/// Builds the CSS2 URL for a family and set of styles.
pub fn css_url(family: &str, styles: &[(u16, bool)]) -> String {
    let fam = family.split_whitespace().collect::<Vec<_>>().join("+");
    let mut tuples: Vec<(u8, u16)> = styles.iter().map(|&(w, i)| (u8::from(i), w)).collect();
    tuples.sort();
    tuples.dedup();
    let any_italic = tuples.iter().any(|t| t.0 == 1);
    if any_italic {
        let list = tuples.iter().map(|(i, w)| format!("{i},{w}")).collect::<Vec<_>>().join(";");
        format!("https://fonts.googleapis.com/css2?family={fam}:ital,wght@{list}")
    } else {
        let list = tuples.iter().map(|(_, w)| w.to_string()).collect::<Vec<_>>().join(";");
        format!("https://fonts.googleapis.com/css2?family={fam}:wght@{list}")
    }
}

/// Parsed `@font-face` rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceRule {
    pub weight: u16,
    pub italic: bool,
    pub url: String,
}

/// Extracts font-face rules (weight, style, TrueType URL) from CSS2 output.
pub fn parse_css(css: &str) -> Vec<FaceRule> {
    let mut out = Vec::new();
    for block in css.split("@font-face").skip(1) {
        let body = match (block.find('{'), block.find('}')) {
            (Some(a), Some(b)) if b > a => &block[a + 1..b],
            _ => continue,
        };
        let mut weight = 400u16;
        let mut italic = false;
        let mut url = None;
        for decl in body.split(';') {
            let Some((k, v)) = decl.split_once(':') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "font-weight" => weight = v.split_whitespace().next().and_then(|w| w.parse().ok()).unwrap_or(400),
                "font-style" => italic = v == "italic",
                "src" => {
                    if let Some(start) = v.find("url(") {
                        let rest = &v[start + 4..];
                        if let Some(end) = rest.find(')') {
                            let u = rest[..end].trim_matches(['"', '\'']).to_string();
                            if u.starts_with("https://fonts.gstatic.com/") {
                                url = Some(u);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some(url) = url {
            out.push(FaceRule { weight, italic, url });
        }
    }
    out
}

/// Safe folder name for a family.
pub fn family_dir(family: &str) -> String {
    family.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()
}

/// Downloads the requested styles (all catalog styles when empty) into
/// `dir/<Family>/`. Returns the files written (already-cached files included).
#[cfg(feature = "download")]
pub fn download(family: &str, styles: &[(u16, bool)], dir: &Path) -> Result<Vec<PathBuf>, DownloadError> {
    let entry = catalog().get(family).ok_or_else(|| DownloadError::UnknownFamily(family.to_string()))?;
    let wanted: Vec<(u16, bool)> = if styles.is_empty() {
        entry.styles.clone()
    } else {
        styles.iter().copied().filter(|s| entry.styles.contains(s)).collect()
    };
    if wanted.is_empty() {
        return Err(DownloadError::Empty(family.to_string()));
    }
    let target = dir.join(family_dir(&entry.family));
    std::fs::create_dir_all(&target)?;
    let file_for = |w: u16, i: bool| target.join(format!("{w}{}.ttf", if i { "i" } else { "" }));

    let missing: Vec<(u16, bool)> = wanted.iter().copied().filter(|&(w, i)| !file_for(w, i).exists()).collect();
    if !missing.is_empty() {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(60)))
            .user_agent("news-ticker-generator")
            .build()
            .into();
        let css = agent
            .get(&css_url(&entry.family, &missing))
            .call()
            .map_err(|e| DownloadError::Network(e.to_string()))?
            .body_mut()
            .read_to_string()
            .map_err(|e| DownloadError::Network(e.to_string()))?;
        let rules = parse_css(&css);
        if rules.is_empty() {
            return Err(DownloadError::Empty(family.to_string()));
        }
        for r in rules {
            let bytes = agent
                .get(&r.url)
                .call()
                .map_err(|e| DownloadError::Network(e.to_string()))?
                .body_mut()
                .with_config()
                .limit(30 * 1024 * 1024)
                .read_to_vec()
                .map_err(|e| DownloadError::Network(e.to_string()))?;
            // Write atomically so a cancelled download never leaves a broken font.
            let dest = file_for(r.weight, r.italic);
            let tmp = dest.with_extension("part");
            std::fs::write(&tmp, &bytes)?;
            std::fs::rename(&tmp, &dest)?;
        }
    }
    Ok(wanted.iter().map(|&(w, i)| file_for(w, i)).filter(|p| p.exists()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_parses() {
        let c = catalog();
        assert!(c.entries.len() > 1500, "{}", c.entries.len());
        let o = c.get("oswald").unwrap();
        assert!(o.styles.contains(&(600, false)));
        assert_eq!(c.search("bebas", 5)[0].family, "Bebas Neue");
        assert!(c.search("", 10).len() == 10);
        assert!(c.search("zzzzzz-nope", 10).is_empty());
    }

    #[test]
    fn css_parsing() {
        let css = "@font-face {\n  font-family: 'Fredoka';\n  font-style: normal;\n  font-weight: 600;\n  font-stretch: normal;\n  src: url(https://fonts.gstatic.com/s/fredoka/a.ttf) format('truetype');\n}\n@font-face {\n  font-style: italic;\n  font-weight: 700;\n  src: url(https://fonts.gstatic.com/s/x/b.ttf) format('truetype');\n}\n@font-face { src: url(https://evil.example/c.ttf); }";
        let r = parse_css(css);
        assert_eq!(r.len(), 2);
        assert_eq!(
            r[0],
            FaceRule { weight: 600, italic: false, url: "https://fonts.gstatic.com/s/fredoka/a.ttf".into() }
        );
        assert!(r[1].italic);
        assert!(parse_css("garbage {{{ @font-face").is_empty());
    }

    #[test]
    fn urls() {
        assert_eq!(
            css_url("Roboto Condensed", &[(700, false), (500, false)]),
            "https://fonts.googleapis.com/css2?family=Roboto+Condensed:wght@500;700"
        );
        assert_eq!(
            css_url("Lato", &[(400, true), (400, false)]),
            "https://fonts.googleapis.com/css2?family=Lato:ital,wght@0,400;1,400"
        );
        assert_eq!(family_dir("Roboto Condensed"), "Roboto_Condensed");
        assert_eq!(family_dir("../../etc"), "______etc");
    }
}
