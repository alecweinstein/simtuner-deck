//! Sim Deck update-availability check (SB-18).
//!
//! Reads the Sim Deck release feed on simtuner.com, which mirrors the Sim Tuner
//! update contract (`GET /api/update/latest?platform=windows` ->
//! `{version, notes, downloadUrl, size}`) on a Sim Deck-specific route. The
//! request runs here rather than in the webview so the CSP stays unchanged and
//! redirects are refused. Version comparison and download-URL validation live in
//! `src/lib/updateCheck.ts` (unit-tested with `deno test`).
//!
//! Every failure is reported as an error or "no release" and never blocks Sim Deck.

use super::Error;

use std::time::Duration;

use tauri::command;

pub const UPDATE_FEED_URL: &str = "https://simtuner.com/api/update/simdeck/latest?platform=windows";
const MAX_FEED_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateFeed {
	pub version: String,
	#[serde(default)]
	pub notes: String,
	#[serde(default)]
	pub download_url: String,
	#[serde(default = "unknown_size")]
	pub size: i64,
}

fn unknown_size() -> i64 {
	-1
}

fn feed_url() -> String {
	// Debug builds only: point at a local mock feed for testing.
	#[cfg(debug_assertions)]
	if let Ok(url) = std::env::var("SIMDECK_UPDATE_FEED_URL")
		&& !url.trim().is_empty()
	{
		return url;
	}
	UPDATE_FEED_URL.to_owned()
}

/// The running Sim Deck version (Cargo package version, e.g. "2.14.23").
#[command]
pub fn get_app_version() -> String {
	crate::built_info::PKG_VERSION.to_owned()
}

/// Returns the latest published Sim Deck release, `None` when simtuner.com has
/// no release configured (204/404), or an error when the feed can't be read.
#[command]
pub async fn fetch_update_feed() -> Result<Option<UpdateFeed>, Error> {
	let client = reqwest::Client::builder()
		.timeout(Duration::from_secs(8))
		.redirect(reqwest::redirect::Policy::none())
		.user_agent(format!("SimDeck/{}", crate::built_info::PKG_VERSION))
		.build()
		.map_err(anyhow::Error::from)?;
	let response = client
		.get(feed_url())
		.header("Accept", "application/json")
		.send()
		.await
		.map_err(|error| anyhow::anyhow!("update check: simtuner.com unreachable ({})", error.without_url()))?;
	match response.status().as_u16() {
		200 => {}
		204 | 404 => return Ok(None),
		status => return Err(anyhow::anyhow!("update check: simtuner.com returned HTTP {status}").into()),
	}
	let body = response.bytes().await.map_err(|error| anyhow::anyhow!("update check: {}", error.without_url()))?;
	if body.len() > MAX_FEED_BYTES {
		return Err(anyhow::anyhow!("update check: feed too large").into());
	}
	Ok(Some(parse_feed(&body)?))
}

fn parse_feed(body: &[u8]) -> Result<UpdateFeed, Error> {
	let feed: UpdateFeed = serde_json::from_slice(body)?;
	if feed.version.trim().is_empty() || feed.version.len() > 64 {
		return Err(anyhow::anyhow!("update check: feed has no usable version").into());
	}
	Ok(feed)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parses_sim_tuner_shaped_feed() {
		let feed =
			parse_feed(br#"{"version":"2.15.0","notes":"Fixes","downloadUrl":"https://simtuner.com/api/update/simdeck/download/2.15.0/windows/SimDeck-Setup-Windows.exe","size":32094889}"#).unwrap();
		assert_eq!(feed.version, "2.15.0");
		assert_eq!(feed.size, 32094889);
		assert!(feed.download_url.ends_with(".exe"));
	}

	#[test]
	fn missing_optional_fields_default() {
		let feed = parse_feed(br#"{"version":"2.15.0"}"#).unwrap();
		assert_eq!(feed.size, -1);
		assert!(feed.notes.is_empty());
	}

	#[test]
	fn rejects_missing_version() {
		assert!(parse_feed(br#"{"version":""}"#).is_err());
		assert!(parse_feed(br#"{"error":"unknown platform"}"#).is_err());
	}
}
