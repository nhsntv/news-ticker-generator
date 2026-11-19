//! Auto-update.
//!
//! Releases publish a signed `latest.json` manifest (cargo-packager format).
//! The app compares versions, shows the notes, and on request downloads the
//! update, verifies its minisign signature against the public key compiled
//! into the app, installs it and restarts.
//!
//! Builds without a public key (local/dev builds) never install anything:
//! they only point the user at the release page.

use std::sync::mpsc;

pub const REPO: &str = "nhsntv/news-ticker-generator";
pub const MANIFEST_URL: &str = "https://github.com/nhsntv/news-ticker-generator/releases/latest/download/latest.json";
pub const RELEASES_URL: &str = "https://github.com/nhsntv/news-ticker-generator/releases/latest";

/// Minisign public key, baked in by the release workflow.
pub fn public_key() -> Option<&'static str> {
    option_env!("NTG_UPDATER_PUBKEY").filter(|k| !k.trim().is_empty())
}

pub fn current_version() -> semver::Version {
    semver::Version::parse(env!("CARGO_PKG_VERSION")).expect("crate version is semver")
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Idle,
    Checking,
    UpToDate,
    Available {
        version: String,
        notes: String,
        can_install: bool,
    },
    Downloading {
        received: usize,
        total: Option<u64>,
    },
    /// Installed; the app restarts to finish.
    Installed,
    Failed(String),
}

enum Msg {
    Status(Status),
}

pub struct Updater {
    pub status: Status,
    rx: Option<mpsc::Receiver<Msg>>,
}

impl Default for Updater {
    fn default() -> Self {
        Self { status: Status::Idle, rx: None }
    }
}

/// Parses the version and notes out of a manifest (works without a key).
pub fn parse_manifest(json: &str) -> Option<(semver::Version, String)> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let ver = v.get("version")?.as_str()?.trim_start_matches('v');
    let notes = v.get("notes").and_then(|n| n.as_str()).unwrap_or("").to_string();
    Some((semver::Version::parse(ver).ok()?, notes))
}

pub fn is_newer(remote: &semver::Version, current: &semver::Version) -> bool {
    remote > current
}

impl Updater {
    pub fn busy(&self) -> bool {
        matches!(self.status, Status::Checking | Status::Downloading { .. })
    }

    /// Call every frame; returns true when the status changed.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        if let Some(rx) = &self.rx {
            while let Ok(Msg::Status(s)) = rx.try_recv() {
                self.status = s;
                changed = true;
            }
        }
        changed
    }

    pub fn check(&mut self, ctx: egui::Context) {
        if self.busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.status = Status::Checking;
        std::thread::spawn(move || {
            let status = match fetch_manifest() {
                Ok(text) => match parse_manifest(&text) {
                    Some((v, notes)) if is_newer(&v, &current_version()) => {
                        Status::Available { version: v.to_string(), notes, can_install: public_key().is_some() }
                    }
                    Some(_) => Status::UpToDate,
                    None => Status::Failed("The update information couldn't be read.".into()),
                },
                Err(e) => Status::Failed(e),
            };
            let _ = tx.send(Msg::Status(status));
            ctx.request_repaint();
        });
    }

    /// Downloads, verifies and installs. Only possible with a public key.
    pub fn install(&mut self, ctx: egui::Context) {
        let Some(key) = public_key() else {
            self.status = Status::Failed(
                "This build can't install updates. Download the new version from the release page.".into(),
            );
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.status = Status::Downloading { received: 0, total: None };
        std::thread::spawn(move || {
            let result = (|| -> Result<(), String> {
                let url = MANIFEST_URL.parse().map_err(|e| format!("{e}"))?;
                let config =
                    cargo_packager_updater::Config { endpoints: vec![url], pubkey: key.to_string(), windows: None };
                let update = cargo_packager_updater::check_update(current_version(), config)
                    .map_err(|e| e.to_string())?
                    .ok_or_else(|| "No update is available any more.".to_string())?;
                let received = std::sync::atomic::AtomicUsize::new(0);
                let tx2 = tx.clone();
                let ctx2 = ctx.clone();
                let bytes = update
                    .download_extended(
                        move |chunk, total| {
                            let r = received.fetch_add(chunk, std::sync::atomic::Ordering::Relaxed) + chunk;
                            let _ = tx2.send(Msg::Status(Status::Downloading { received: r, total }));
                            ctx2.request_repaint();
                        },
                        || {},
                    )
                    .map_err(|e| e.to_string())?;
                // `install` verifies the signature before touching anything.
                update.install(bytes).map_err(|e| e.to_string())?;
                Ok(())
            })();
            let _ = tx.send(Msg::Status(match result {
                Ok(()) => Status::Installed,
                Err(e) => Status::Failed(format!("Update failed: {e}")),
            }));
            ctx.request_repaint();
        });
    }
}

fn fetch_manifest() -> Result<String, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(15)))
        .user_agent("news-ticker-generator")
        .build()
        .into();
    let mut resp = agent.get(MANIFEST_URL).call().map_err(|e| match e {
        ureq::Error::StatusCode(404) => "No releases have been published yet.".to_string(),
        e => format!("Couldn't check for updates: {e}"),
    })?;
    resp.body_mut().with_config().limit(1024 * 1024).read_to_string().map_err(|e| e.to_string())
}

/// Restarts the app after an update.
pub fn restart() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).spawn();
    }
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_parsing() {
        let j = r#"{"version":"v0.2.0","notes":"Faster export","pub_date":"2026-12-01T00:00:00Z","platforms":{}}"#;
        let (v, n) = parse_manifest(j).unwrap();
        assert_eq!(v, semver::Version::new(0, 2, 0));
        assert_eq!(n, "Faster export");
        assert!(is_newer(&v, &semver::Version::new(0, 1, 0)));
        assert!(!is_newer(&semver::Version::new(0, 1, 0), &semver::Version::new(0, 1, 0)));
        assert!(parse_manifest("{}").is_none());
        assert!(parse_manifest("not json").is_none());
        assert!(parse_manifest(r#"{"version":"banana"}"#).is_none());
    }

    /// The manifest written by scripts/make-update-manifest.py must be what the
    /// updater library expects.
    #[test]
    fn release_manifest_matches_updater_format() {
        let j = r#"{"version":"0.1.0","notes":"x","pub_date":"2026-11-19T21:57:03Z","platforms":{
            "macos-aarch64":{"url":"https://example.com/a.app.tar.gz","signature":"c2ln","format":"app"},
            "windows-x86_64":{"url":"https://example.com/s.exe","signature":"c2ln","format":"nsis"}}}"#;
        let r: cargo_packager_updater::RemoteRelease = serde_json::from_str(j).expect("valid manifest");
        assert_eq!(r.version, semver::Version::new(0, 1, 0));
        assert_eq!(r.download_url("macos-aarch64").unwrap().as_str(), "https://example.com/a.app.tar.gz");
        assert!(matches!(r.format("windows-x86_64").unwrap(), cargo_packager_updater::UpdateFormat::Nsis));
        assert!(r.download_url("linux-x86_64").is_err());
        // Unsigned releases publish an empty platform list; that must still parse.
        let empty = r#"{"version":"0.1.0","notes":"","pub_date":"2026-11-19T21:57:03Z","platforms":{}}"#;
        assert!(serde_json::from_str::<cargo_packager_updater::RemoteRelease>(empty).is_ok());
    }
}
