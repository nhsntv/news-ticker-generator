//! Fonts for News Ticker Generator.
//!
//! Three sources feed one font database:
//! - **Bundled**: the NTV theme fonts (Oswald, Roboto Condensed, Fredoka), so
//!   the default look renders identically on every machine.
//! - **System**: everything installed on the computer.
//! - **Google Fonts**: any family from the catalog, downloaded once as static
//!   TrueType instances and cached on disk.

pub mod google;

pub use cosmic_text;
pub use cosmic_text::fontdb;

use cosmic_text::{FontSystem, SwashCache};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Fonts shipped inside the binary: (file name, bytes).
pub const BUNDLED: &[(&str, &[u8])] = &[
    ("Oswald-400.ttf", include_bytes!("../fonts/Oswald-400.ttf")),
    ("Oswald-500.ttf", include_bytes!("../fonts/Oswald-500.ttf")),
    ("Oswald-600.ttf", include_bytes!("../fonts/Oswald-600.ttf")),
    ("Oswald-700.ttf", include_bytes!("../fonts/Oswald-700.ttf")),
    ("RobotoCondensed-400.ttf", include_bytes!("../fonts/RobotoCondensed-400.ttf")),
    ("RobotoCondensed-500.ttf", include_bytes!("../fonts/RobotoCondensed-500.ttf")),
    ("RobotoCondensed-700.ttf", include_bytes!("../fonts/RobotoCondensed-700.ttf")),
    ("Fredoka-600.ttf", include_bytes!("../fonts/Fredoka-600.ttf")),
    ("Fredoka-700.ttf", include_bytes!("../fonts/Fredoka-700.ttf")),
];

/// SIL Open Font License texts for the bundled fonts.
pub const BUNDLED_LICENSES: &[(&str, &str)] = &[
    ("Oswald", include_str!("../fonts/OFL-oswald.txt")),
    ("Roboto Condensed", include_str!("../fonts/OFL-robotocondensed.txt")),
    ("Fredoka", include_str!("../fonts/OFL-fredoka.txt")),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    Bundled,
    Google,
    System,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Bundled => "Built-in",
            Source::Google => "Google Fonts",
            Source::System => "System",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Family {
    pub name: String,
    pub source: Source,
    /// Available (weight, italic) pairs.
    pub styles: Vec<(u16, bool)>,
}

#[derive(Clone, Debug)]
pub struct Options {
    /// Load fonts installed on the system.
    pub system: bool,
    /// Where downloaded Google Fonts live. `None` disables the cache.
    pub cache_dir: Option<PathBuf>,
}

impl Default for Options {
    fn default() -> Self {
        Self { system: true, cache_dir: default_cache_dir() }
    }
}

pub fn default_cache_dir() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("news-ticker-generator").join("fonts"))
}

pub struct FontLibrary {
    pub fs: FontSystem,
    pub swash: SwashCache,
    cache_dir: Option<PathBuf>,
    families: Vec<Family>,
    /// Bumped whenever fonts are added, so renderers can drop caches.
    generation: u64,
}

impl FontLibrary {
    pub fn new(opts: Options) -> Self {
        let mut db = fontdb::Database::new();
        for (_, data) in BUNDLED {
            db.load_font_data(data.to_vec());
        }
        if let Some(dir) = &opts.cache_dir {
            load_dir(&mut db, &dir.join("google"));
        }
        if opts.system {
            db.load_system_fonts();
        }
        let fs = FontSystem::new_with_locale_and_db("en-US".into(), db);
        let mut lib =
            Self { fs, swash: SwashCache::new(), cache_dir: opts.cache_dir, families: Vec::new(), generation: 0 };
        lib.refresh_families();
        lib
    }

    /// A copy for another thread. Font files are shared (memory-mapped), so
    /// this is cheap compared with scanning the system again.
    pub fn fork(&self) -> Self {
        let db = self.fs.db().clone();
        let fs = FontSystem::new_with_locale_and_db("en-US".into(), db);
        Self {
            fs,
            swash: SwashCache::new(),
            cache_dir: self.cache_dir.clone(),
            families: self.families.clone(),
            generation: self.generation,
        }
    }

    /// Only the bundled fonts: identical output on every machine (used by tests).
    pub fn bundled_only() -> Self {
        Self::new(Options { system: false, cache_dir: None })
    }

    pub fn cache_dir(&self) -> Option<&Path> {
        self.cache_dir.as_deref()
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn db(&self) -> &fontdb::Database {
        self.fs.db()
    }

    /// Installed families, sorted by name.
    pub fn families(&self) -> &[Family] {
        &self.families
    }

    pub fn has_family(&self, name: &str) -> bool {
        self.families.iter().any(|f| f.name.eq_ignore_ascii_case(name))
    }

    /// True when the exact family/weight/style is installed (no fallback).
    pub fn has_style(&self, family: &str, weight: u16, italic: bool) -> bool {
        self.families
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case(family))
            .is_some_and(|f| f.styles.iter().any(|&(w, i)| w == weight && i == italic))
    }

    /// The closest installed weight for a family (for UI hints).
    pub fn nearest_weight(&self, family: &str, weight: u16) -> Option<u16> {
        let f = self.families.iter().find(|f| f.name.eq_ignore_ascii_case(family))?;
        f.styles.iter().map(|s| s.0).min_by_key(|w| w.abs_diff(weight))
    }

    /// Adds a font file's bytes (e.g. a just-downloaded Google Font).
    pub fn add_font_data(&mut self, data: Vec<u8>) {
        self.fs.db_mut().load_font_data(data);
        self.after_change();
    }

    pub fn add_font_file(&mut self, path: &Path) -> std::io::Result<()> {
        let data = std::fs::read(path)?;
        self.add_font_data(data);
        Ok(())
    }

    fn after_change(&mut self) {
        self.swash = SwashCache::new();
        self.generation += 1;
        self.refresh_families();
    }

    fn refresh_families(&mut self) {
        let bundled: std::collections::HashSet<&str> = ["Oswald", "Roboto Condensed", "Fredoka"].into_iter().collect();
        let google_dir = self.cache_dir.as_ref().map(|d| d.join("google"));
        let mut map: BTreeMap<String, Family> = BTreeMap::new();
        for face in self.fs.db().faces() {
            let Some((name, _)) = face.families.first() else { continue };
            let source = match &face.source {
                fontdb::Source::Binary(_) => {
                    if bundled.contains(name.as_str()) {
                        Source::Bundled
                    } else {
                        Source::Google
                    }
                }
                fontdb::Source::File(p) | fontdb::Source::SharedFile(p, _) => {
                    if google_dir.as_ref().is_some_and(|g| p.starts_with(g)) { Source::Google } else { Source::System }
                }
            };
            let italic = face.style != fontdb::Style::Normal;
            let entry = map.entry(name.to_lowercase()).or_insert_with(|| Family {
                name: name.clone(),
                source,
                styles: Vec::new(),
            });
            entry.source = entry.source.min(source);
            if !entry.styles.contains(&(face.weight.0, italic)) {
                entry.styles.push((face.weight.0, italic));
            }
        }
        let mut v: Vec<Family> = map.into_values().collect();
        for f in &mut v {
            f.styles.sort();
        }
        v.sort_by_key(|a| a.name.to_lowercase());
        self.families = v;
    }

    /// Downloads a Google Fonts family (the requested styles) into the cache and
    /// loads it. Blocking: call from a worker thread in interactive apps.
    #[cfg(feature = "download")]
    pub fn download_google(&mut self, family: &str, styles: &[(u16, bool)]) -> Result<usize, google::DownloadError> {
        let dir = self.cache_dir.clone().ok_or(google::DownloadError::NoCacheDir)?;
        let files = google::download(family, styles, &dir.join("google"))?;
        let n = files.len();
        for f in files {
            if let Ok(data) = std::fs::read(&f) {
                self.fs.db_mut().load_font_data(data);
            }
        }
        self.after_change();
        Ok(n)
    }
}

fn load_dir(db: &mut fontdb::Database, dir: &Path) {
    if dir.is_dir() {
        db.load_fonts_dir(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_fonts_load() {
        let lib = FontLibrary::bundled_only();
        for name in ["Oswald", "Roboto Condensed", "Fredoka"] {
            assert!(lib.has_family(name), "{name} missing: {:?}", lib.families());
        }
        assert!(lib.has_style("Oswald", 600, false));
        assert!(!lib.has_style("Oswald", 900, false));
        assert_eq!(lib.nearest_weight("Oswald", 650), Some(600));
        assert!(lib.families().iter().all(|f| f.source == Source::Bundled));
    }

    #[test]
    fn cached_files_are_google() {
        let tmp = tempfile::tempdir().unwrap();
        let g = tmp.path().join("google").join("Oswald");
        std::fs::create_dir_all(&g).unwrap();
        // Use a bundled file as a stand-in for a downloaded one with a new family name
        // (fontdb reads the name from the file, so it stays "Fredoka").
        std::fs::write(g.join("x.ttf"), BUNDLED[7].1).unwrap();
        let lib = FontLibrary::new(Options { system: false, cache_dir: Some(tmp.path().to_path_buf()) });
        // Bundled source wins when both exist.
        assert_eq!(lib.families().iter().find(|f| f.name == "Fredoka").unwrap().source, Source::Bundled);
    }
}
