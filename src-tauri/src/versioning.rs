//! Keeps the version stored in settings.json in step with the running build.
//!
//! OpenDeck only rewrote the stored version when the major or minor number grew, so a patch update
//! (2.15.0 -> 2.15.2) left the top bar and Settings showing the old number. The downgrade guard
//! stays on major.minor so a newer configuration is still protected.

use semver::Version;

#[derive(Debug, PartialEq, Eq)]
pub enum StoredVersion {
	/// The configuration was written by a newer major.minor than this build.
	UpgradeRequired,
	/// settings.json records a different version of the same or an older minor: store the running one.
	Update,
	/// Nothing to do.
	Keep,
}

pub fn check_stored_version(current: &Version, stored: &Version) -> StoredVersion {
	use std::cmp::Ordering;
	match (current.major, current.minor).cmp(&(stored.major, stored.minor)) {
		Ordering::Less => StoredVersion::UpgradeRequired,
		Ordering::Greater => StoredVersion::Update,
		Ordering::Equal if current.patch != stored.patch => StoredVersion::Update,
		Ordering::Equal => StoredVersion::Keep,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn v(text: &str) -> Version {
		Version::parse(text).unwrap()
	}

	#[test]
	fn a_patch_update_refreshes_the_displayed_version() {
		assert_eq!(check_stored_version(&v("2.15.4"), &v("2.15.0")), StoredVersion::Update);
		assert_eq!(check_stored_version(&v("2.15.2"), &v("2.15.1")), StoredVersion::Update);
	}

	#[test]
	fn a_minor_update_refreshes_it_too() {
		assert_eq!(check_stored_version(&v("2.16.0"), &v("2.15.9")), StoredVersion::Update);
	}

	#[test]
	fn the_same_version_changes_nothing_and_a_patch_rollback_shows_the_real_version() {
		assert_eq!(check_stored_version(&v("2.15.2"), &v("2.15.2")), StoredVersion::Keep);
		// Rolling back to 2.15.1 never blocks the app and shows 2.15.1.
		assert_eq!(check_stored_version(&v("2.15.1"), &v("2.15.2")), StoredVersion::Update);
	}

	#[test]
	fn a_newer_minor_configuration_still_blocks_an_older_build() {
		assert_eq!(check_stored_version(&v("2.14.23"), &v("2.15.0")), StoredVersion::UpgradeRequired);
	}
}
