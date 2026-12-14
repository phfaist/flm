//! This module requests the latest release of FLM from GitHub and reads its version.
//!
//! [`latest_release`] sends one request for GitHub's description of the latest release of
//! FLM's repository ([`LATEST_RELEASE`]). GitHub's latest release is the most recent release
//! that is neither a pre-release nor a draft. The version of the release is read from its
//! tag, `vX.Y.Z`. [`release_page`] returns the address of the page of a release, which lists
//! the files to download.

use std::fmt;

use flm_host::download::Downloader;
use semver::Version;
use serde_json::Value;

/// The address of GitHub's description of the latest release of FLM. The description is a
/// JSON object whose key `tag_name` contains the tag of the release.
pub const LATEST_RELEASE: &str = "https://api.github.com/repos/phfaist/flm/releases/latest";

/// The beginning of the address of the page of a release on GitHub. The version of the
/// release follows it ([`release_page`]).
const RELEASE_PAGES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/tag/v");

/// A `Failure` is the reason why a check for updates failed. Its text ([`fmt::Display`]) is
/// the message shown to the author.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// The request failed, with the reason that the downloader reports.
    Request(String),
    /// GitHub's answer is not a JSON object with a text under the key `tag_name`.
    MissingTag,
    /// The tag of the release, given here, is not `v` followed by a version.
    InvalidTag(String),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::Request(reason) => write!(f, "Failed to check for updates: {reason}"),
            Failure::MissingTag => write!(f, "Failed to check for updates: missing release tag in the answer of ‘{LATEST_RELEASE}’"),
            Failure::InvalidTag(tag) => write!(f, "Failed to check for updates: invalid release tag ‘{tag}’ (release tags must have the form ‘vX.Y.Z’)"),
        }
    }
}

/// Requests GitHub's description of the latest release of FLM ([`LATEST_RELEASE`]) with
/// `downloader`, and returns the version of the release.
///
/// # Errors
///
/// Returns the [`Failure`] of a request that failed, or of an answer without a valid release
/// tag.
pub fn latest_release(downloader: &dyn Downloader) -> Result<Version, Failure> {
    let answer = downloader.get(LATEST_RELEASE).map_err(Failure::Request)?;
    release_version(&answer.bytes)
}

/// Returns the version of the release that `description` describes. `description` is
/// GitHub's JSON object for a release. The version is the text under the key `tag_name`
/// without its leading `v` (`0.9.0` for the tag `v0.9.0`).
///
/// # Errors
///
/// Returns [`Failure::MissingTag`] when `description` is not such an object, and
/// [`Failure::InvalidTag`] when the tag is not `v` followed by a version.
fn release_version(description: &[u8]) -> Result<Version, Failure> {
    let description: Value = serde_json::from_slice(description).map_err(|_| Failure::MissingTag)?;
    let tag = description.get("tag_name").and_then(Value::as_str).ok_or(Failure::MissingTag)?;
    tag.strip_prefix('v').and_then(|version| Version::parse(version).ok()).ok_or_else(|| Failure::InvalidTag(tag.to_owned()))
}

/// Returns the address of the page of the release of version `version` on GitHub
/// (`https://github.com/phfaist/flm/releases/tag/v0.9.0` for the version `0.9.0`). The page
/// shows the release notes and lists the files of the release.
pub fn release_page(version: &Version) -> String {
    format!("{RELEASE_PAGES}{version}")
}

#[cfg(test)]
mod tests {
    use flm_host::download::Response;
    use tauri::Url;

    use super::*;

    /// A downloader that returns `description` for GitHub's latest release of FLM, and fails
    /// for any other address.
    struct Answering(String);

    impl Downloader for Answering {
        fn get(&self, url: &str) -> Result<Response, String> {
            if url == LATEST_RELEASE { Ok(Response { bytes: self.0.clone().into_bytes(), media_type: None }) } else { Err(format!("unexpected address ‘{url}’")) }
        }
    }

    /// A downloader with no network.
    struct Failing;

    impl Downloader for Failing {
        fn get(&self, _url: &str) -> Result<Response, String> {
            Err(String::from("no network"))
        }
    }

    fn latest(description: &str) -> Result<Version, Failure> {
        latest_release(&Answering(description.to_owned()))
    }

    #[test]
    fn the_version_of_the_latest_release_is_its_tag_without_the_v() {
        let description = r#"{"tag_name": "v0.9.0", "name": "flm 0.9.0", "prerelease": false}"#;
        assert_eq!(latest(description), Ok(Version::new(0, 9, 0)));
    }

    #[test]
    fn a_failed_request_or_an_answer_without_a_version_is_a_failure() {
        assert_eq!(latest_release(&Failing), Err(Failure::Request(String::from("no network"))));
        for description in ["not JSON", "[]", r#"{"name": "flm 0.9.0"}"#, r#"{"tag_name": 9}"#] {
            assert_eq!(latest(description), Err(Failure::MissingTag), "{description}");
        }
        for tag in ["0.9.0", "v0.9", "latest"] {
            assert_eq!(latest(&format!(r#"{{"tag_name": "{tag}"}}"#)), Err(Failure::InvalidTag(tag.to_owned())), "{tag}");
        }
    }

    #[test]
    fn the_addresses_are_those_of_the_crate_s_repository() {
        let repository = Url::parse(env!("CARGO_PKG_REPOSITORY")).unwrap();
        assert_eq!(repository.host_str(), Some("github.com"));
        assert_eq!(LATEST_RELEASE, format!("https://api.github.com/repos{}/releases/latest", repository.path()));
        assert_eq!(release_page(&Version::new(0, 9, 0)), format!("{repository}/releases/tag/v0.9.0"));
    }
}
