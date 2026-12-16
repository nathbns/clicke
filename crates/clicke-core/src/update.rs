//! Update checks: Clické's latest GitHub release against the running version. No install in
//! place (Sparkle's job in the Swift app): a newer release is announced with a link to its page.
//!
//! Pure: the app fetches [`LATEST_RELEASE_URL`] with [`REQUEST_HEADERS`] and hands the answer to
//! [`interpret`]; when to check again is [`is_check_due`] / [`next_check_in`] on an injected clock.

use std::cmp::Ordering;
use std::fmt;

/// GitHub's "latest release" endpoint (drafts and pre-releases are never "latest").
pub const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/nathbns/clicke/releases/latest";
/// The releases page, when an answer's own page link isn't a GitHub one.
pub const RELEASES_PAGE: &str = "https://github.com/nathbns/clicke/releases/latest";
/// GitHub asks every API client for a User-Agent.
pub const REQUEST_HEADERS: [(&str, &str); 2] = [("User-Agent", "Clicke"), ("Accept", "application/vnd.github+json")];
/// Automatic checks: once a day (Sparkle's `SUScheduledCheckInterval` in the Swift Info.plist).
pub const CHECK_INTERVAL: f64 = 86_400.0;

/// Whether to check automatically: Sparkle's own key, so the Swift app's choice carries over.
/// Unset until the user answers (Sparkle asks on the second launch).
pub const AUTOMATIC_CHECKS_KEY: &str = "SUEnableAutomaticChecks";
/// Set at the first launch; the question about automatic checks comes on the next one (Sparkle's
/// own key).
pub const HAS_LAUNCHED_BEFORE_KEY: &str = "SUHasLaunchedBefore";
/// The last check's time, in seconds since 1970. Not Sparkle's `SULastCheckTime`, which holds a
/// date the Swift app would misread as a number.
pub const LAST_CHECK_KEY: &str = "UpdateLastCheckTime";

/// A version number: "4.10.1", "v4.1", "4". Missing parts count as 0 ("4.1" == "4.1.0"); a
/// pre-release or build suffix ("-beta", "+42") is ignored.
#[derive(Clone, Debug)]
pub struct Version {
    parts: Vec<u64>,
}

impl Version {
    /// `None` unless the text is dot-separated numbers, after an optional "v".
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.trim();
        let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
        let numbers = text.split(['-', '+']).next()?;
        let parts = numbers.split('.').map(|p| p.parse::<u64>().ok()).collect::<Option<Vec<_>>>()?;
        Some(Version { parts })
    }

    fn part(&self, i: usize) -> u64 { self.parts.get(i).copied().unwrap_or(0) }
}

impl Ord for Version {
    fn cmp(&self, other: &Version) -> Ordering {
        let len = self.parts.len().max(other.parts.len());
        (0..len).map(|i| self.part(i).cmp(&other.part(i))).find(|o| o.is_ne()).unwrap_or(Ordering::Equal)
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Version) -> Option<Ordering> { Some(self.cmp(other)) }
}

impl PartialEq for Version {
    fn eq(&self, other: &Version) -> bool { self.cmp(other).is_eq() }
}

impl Eq for Version {}

impl fmt::Display for Version {
    /// "4.1.0" as it was written, without the "v".
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text: Vec<String> = self.parts.iter().map(u64::to_string).collect();
        f.write_str(&text.join("."))
    }
}

/// A published release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    /// Its page on GitHub (`html_url`), to open in the browser.
    pub page_url: String,
}

/// What a check found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A newer version than the running one.
    Available(Release),
    UpToDate,
}

/// Why a check found nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckError {
    /// No answer (offline, timeout); the system's description.
    Network(String),
    /// GitHub answered with an error status (403/429 when rate limited, 404 without releases).
    Status(i64),
    /// The answer isn't a release Clické understands.
    BadResponse,
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CheckError::Network(detail) => write!(f, "{detail}"),
            CheckError::Status(403 | 429) => f.write_str("GitHub is limiting requests. Try again later."),
            CheckError::Status(404) => f.write_str("No release has been published yet."),
            CheckError::Status(status) => write!(f, "GitHub answered with status {status}."),
            CheckError::BadResponse => f.write_str("GitHub’s answer couldn’t be read."),
        }
    }
}

#[derive(serde::Deserialize)]
struct LatestRelease {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// The release in a "latest release" JSON answer; `Ok(None)` for a draft or a pre-release (never
/// offered).
pub fn parse_release(json: &[u8]) -> Result<Option<Release>, CheckError> {
    let latest: LatestRelease = serde_json::from_slice(json).map_err(|_| CheckError::BadResponse)?;
    if latest.draft || latest.prerelease {
        return Ok(None);
    }
    let version = Version::parse(&latest.tag_name).ok_or(CheckError::BadResponse)?;
    // Only GitHub pages open in the browser.
    let page_url = if latest.html_url.starts_with("https://github.com/") { latest.html_url } else { RELEASES_PAGE.to_string() };
    Ok(Some(Release { version, page_url }))
}

/// What an answer (`status`, `body`) means for the running version (`current`). An unreadable
/// running version ("dev") is older than any release.
pub fn interpret(status: i64, body: &[u8], current: &str) -> Result<Outcome, CheckError> {
    if status != 200 {
        return Err(CheckError::Status(status));
    }
    let Some(release) = parse_release(body)? else { return Ok(Outcome::UpToDate) };
    match Version::parse(current) {
        Some(running) if running >= release.version => Ok(Outcome::UpToDate),
        _ => Ok(Outcome::Available(release)),
    }
}

/// Whether an automatic check is due at `now` (seconds since 1970): never checked, more than
/// [`CHECK_INTERVAL`] since the last one, or a last check in the future (the clock went back).
pub fn is_check_due(last_check: Option<f64>, now: f64) -> bool {
    match last_check {
        None => true,
        Some(last) => now < last || now - last >= CHECK_INTERVAL,
    }
}

/// Seconds until the next automatic check is due (0 when it is).
pub fn next_check_in(last_check: Option<f64>, now: f64) -> f64 {
    match last_check {
        Some(last) if !is_check_due(last_check, now) => last + CHECK_INTERVAL - now,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version { Version::parse(text).unwrap() }

    #[test]
    fn versions_parse_with_or_without_v() {
        assert_eq!(v("v4.1.0"), v("4.1"));
        assert_eq!(v("V4"), v("4.0.0"));
        assert_eq!(v(" 4.2 "), v("4.2"));
        assert_eq!(v("4.1.0-beta.2"), v("4.1"));
        assert_eq!(v("4.1+42").to_string(), "4.1");
        for bad in ["", "v", "four", "4..1", "4.x", "4.1.", "-1"] {
            assert!(Version::parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(v("4.10") > v("4.9"));
        assert!(v("4.0.1") > v("4"));
        assert!(v("5") > v("4.99.99"));
        assert!(v("v4.1") < v("4.1.1"));
        assert_eq!(v("4.1").cmp(&v("4.1.0.0")), Ordering::Equal);
    }

    const LATEST: &str = r#"{"url":"https://api.github.com/repos/nathbns/clicke/releases/1","html_url":"https://github.com/nathbns/clicke/releases/tag/v4.1.0","tag_name":"v4.1.0","name":"Clické 4.1","draft":false,"prerelease":false,"assets":[]}"#;

    #[test]
    fn parses_the_latest_release() {
        let release = parse_release(LATEST.as_bytes()).unwrap().unwrap();
        assert_eq!(release.version, v("4.1"));
        assert_eq!(release.page_url, "https://github.com/nathbns/clicke/releases/tag/v4.1.0");
    }

    #[test]
    fn drafts_prereleases_and_odd_answers() {
        assert_eq!(parse_release(br#"{"tag_name":"v5","html_url":"https://github.com/x","draft":true}"#), Ok(None));
        assert_eq!(parse_release(br#"{"tag_name":"v5","prerelease":true}"#), Ok(None));
        assert_eq!(parse_release(br#"{"message":"Not Found"}"#), Err(CheckError::BadResponse));
        assert_eq!(parse_release(br#"{"tag_name":"nightly"}"#), Err(CheckError::BadResponse));
        assert_eq!(parse_release(b"<html>"), Err(CheckError::BadResponse));
        // Only GitHub links open.
        let release = parse_release(br#"{"tag_name":"4.2","html_url":"http://evil.example/"}"#).unwrap().unwrap();
        assert_eq!(release.page_url, RELEASES_PAGE);
    }

    #[test]
    fn interprets_answers_against_the_running_version() {
        let latest = LATEST.as_bytes();
        assert!(matches!(interpret(200, latest, "4.0.0"), Ok(Outcome::Available(r)) if r.version == v("4.1")));
        assert_eq!(interpret(200, latest, "4.1"), Ok(Outcome::UpToDate));
        assert_eq!(interpret(200, latest, "4.10"), Ok(Outcome::UpToDate));
        assert!(matches!(interpret(200, latest, "dev"), Ok(Outcome::Available(_))));
        assert_eq!(interpret(200, br#"{"tag_name":"v9","prerelease":true}"#, "4.0"), Ok(Outcome::UpToDate));
        assert_eq!(interpret(404, b"{}", "4.0"), Err(CheckError::Status(404)));
        assert_eq!(interpret(403, latest, "4.0"), Err(CheckError::Status(403)));
        assert_eq!(CheckError::Status(429).to_string(), "GitHub is limiting requests. Try again later.");
    }

    #[test]
    fn a_check_is_due_daily() {
        let now = 1_765_000_000.0;
        assert!(is_check_due(None, now));
        assert!(!is_check_due(Some(now - 3_600.0), now));
        assert!(is_check_due(Some(now - CHECK_INTERVAL), now));
        assert!(is_check_due(Some(now + 60.0), now), "the clock went back");
        assert_eq!(next_check_in(None, now), 0.0);
        assert_eq!(next_check_in(Some(now - 3_600.0), now), CHECK_INTERVAL - 3_600.0);
        assert_eq!(next_check_in(Some(now - 2.0 * CHECK_INTERVAL), now), 0.0);
    }
}
