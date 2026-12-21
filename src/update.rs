//! Optional update check.
//!
//! The only network use in the program, and it is off until the user turns it on. It asks GitHub for
//! the latest published release of this project, compares version numbers and, when there is a newer
//! one, offers a link to its release page. It never downloads or runs anything: installing stays a
//! deliberate act, so a hijacked reply cannot make the program run unsigned code.

use eframe::egui;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const LATEST: &str = "https://api.github.com/repos/RogueAssassin/Diffwright/releases/latest";
const PAGE_PREFIX: &str = "https://github.com/RogueAssassin/Diffwright/";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub url: String,
}

pub enum State {
    Idle,
    Checking(Receiver<Result<Release, String>>),
    UpToDate,
    Available(Release),
    Failed(String),
}

impl State {
    pub fn checking(&self) -> bool {
        matches!(self, State::Checking(_))
    }

    pub fn available(&self) -> Option<&Release> {
        match self {
            State::Available(r) => Some(r),
            _ => None,
        }
    }

    /// One line for the About window and the status bar.
    pub fn describe(&self) -> String {
        match self {
            State::Idle => "Not checked".into(),
            State::Checking(_) => "Checking…".into(),
            State::UpToDate => "You have the latest version".into(),
            State::Available(r) => format!("Version {} is available", r.version),
            State::Failed(e) => format!("Could not check: {e}"),
        }
    }
}

/// Starts a check on another thread; the result arrives on the returned channel.
pub fn start(ctx: &egui::Context) -> State {
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(fetch());
        ctx.request_repaint();
    });
    State::Checking(rx)
}

/// Moves a finished check into its result. Call once per frame while checking.
pub fn poll(state: &mut State, current: &str) {
    let State::Checking(rx) = state else { return };
    let Ok(result) = rx.try_recv() else { return };
    *state = match result {
        Ok(r) if is_newer(&r.version, current) => State::Available(r),
        Ok(_) => State::UpToDate,
        Err(e) => State::Failed(e),
    };
}

fn fetch() -> Result<Release, String> {
    // the plain ring provider: only TLS 1.2 and 1.3 to github.com are needed, so the missing
    // post-quantum key exchange that the deprecation notice mentions does not matter here
    #[allow(deprecated)]
    let crypto = Arc::new(rustls::crypto::ring::default_provider());
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(crypto)
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(Duration::from_secs(10)))
        // Nothing identifying is sent: the program name and version only.
        .user_agent(format!("Diffwright/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let body = agent
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    parse_release(&body)
}

fn parse_release(body: &str) -> Result<Release, String> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(|e| format!("unreadable reply ({e})"))?;
    let tag = v["tag_name"].as_str().ok_or("reply has no version")?;
    let url = v["html_url"].as_str().ok_or("reply has no link")?;
    // Only ever link to this project's own pages, whatever the reply says.
    if !url.starts_with(PAGE_PREFIX) {
        return Err("reply points somewhere unexpected".into());
    }
    if parse_version(tag).is_none() {
        return Err(format!("unrecognised version \"{tag}\""));
    }
    Ok(Release { version: tag.trim_start_matches('v').to_string(), url: url.to_string() })
}

/// "v1.2.3" or "1.2" as numbers; anything after a `-` or `+` (pre-release, build) is ignored.
fn parse_version(s: &str) -> Option<[u64; 3]> {
    let core = s.trim().trim_start_matches('v').split(['-', '+']).next()?;
    let mut out = [0u64; 3];
    let mut parts = core.split('.');
    for slot in out.iter_mut() {
        match parts.next() {
            Some(p) => *slot = p.parse().ok()?,
            None => break,
        }
    }
    if parts.next().is_some() { None } else { Some(out) }
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer("v1.2.0", "1.1.9"));
        assert!(is_newer("1.10.0", "1.9.0"));
        assert!(!is_newer("1.1.0", "1.1.0"));
        assert!(!is_newer("1.0.9", "1.1.0"));
        assert!(!is_newer("garbage", "1.1.0"));
        assert!(!is_newer("1.2.3.4", "1.1.0"));
    }

    /// Needs the internet: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn live_check_reaches_github() {
        let r = fetch().expect("GitHub should answer");
        assert!(parse_version(&r.version).is_some());
        println!("latest: {} {}", r.version, r.url);
    }

    #[test]
    fn accepts_only_this_projects_pages() {
        let ok = r#"{"tag_name":"v1.2.0","html_url":"https://github.com/RogueAssassin/Diffwright/releases/tag/v1.2.0"}"#;
        assert_eq!(parse_release(ok).unwrap().version, "1.2.0");
        let evil = r#"{"tag_name":"v9.0.0","html_url":"https://example.com/download"}"#;
        assert!(parse_release(evil).is_err());
        assert!(parse_release("not json").is_err());
        assert!(parse_release(r#"{"tag_name":"nightly","html_url":"https://github.com/RogueAssassin/Diffwright/x"}"#).is_err());
    }
}
