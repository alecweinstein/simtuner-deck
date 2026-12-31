/// <reference lib="deno.ns" />
import { compareVersions, evaluateFeed, formatSize, isOfficialDownloadUrl, notesToPlainText, parseVersion } from "../src/lib/updateCheck.ts";

function assert(condition: unknown, message: string) {
	if (!condition) throw new Error(message);
}

const url = (v: string) => `https://simtuner.com/api/update/simdeck/download/${v}/windows/SimDeck-Setup-Windows.exe`;

Deno.test("compareVersions orders semver like Sim Tuner", () => {
	assert(compareVersions("2.15.0", "2.14.23") > 0, "minor bump is newer");
	assert(compareVersions("2.14.24", "2.14.23") > 0, "patch bump is newer");
	assert(compareVersions("2.14.23", "2.14.23") == 0, "same version");
	assert(compareVersions("2.14.9", "2.14.23") < 0, "numeric, not string, compare");
	assert(compareVersions("3.0.0", "2.99.99") > 0, "major bump");
	assert(compareVersions("v2.15.0", "2.15.0") == 0, "leading v ignored");
	assert(compareVersions("2.15.0-beta.1", "2.15.0") < 0, "prerelease sorts before stable");
	assert(compareVersions("2.15.0-beta.2", "2.15.0-beta.10") < 0, "numeric prerelease ids");
	assert(compareVersions("2.15.0-beta.1", "2.14.23") > 0, "prerelease of a later version is newer");
	assert(compareVersions("garbage", "2.14.23") == 0, "unparseable never newer");
	assert(parseVersion("2.14") == null, "needs three parts");
});

Deno.test("only simtuner.com Sim Deck installer URLs are accepted", () => {
	assert(isOfficialDownloadUrl(url("2.15.0")), "official URL");
	assert(!isOfficialDownloadUrl("http://simtuner.com/api/update/simdeck/download/2.15.0/windows/x.exe"), "http rejected");
	assert(!isOfficialDownloadUrl("https://evil.com/api/update/simdeck/download/2.15.0/windows/x.exe"), "other host");
	assert(!isOfficialDownloadUrl("https://simtuner.com.evil.com/api/update/simdeck/download/x.exe"), "lookalike host");
	assert(!isOfficialDownloadUrl("https://simtuner.com:8443/api/update/simdeck/download/x.exe"), "port");
	assert(!isOfficialDownloadUrl("https://simtuner.com/api/update/download/3.2.8/windows/SimTuner-Setup-Windows.exe"), "Sim Tuner installer");
	assert(!isOfficialDownloadUrl("https://simtuner.com/api/update/simdeck/download/2.15.0/windows/notes.zip"), "not an exe");
	assert(!isOfficialDownloadUrl(""), "empty");
	assert(!isOfficialDownloadUrl("not a url"), "garbage");
});

Deno.test("evaluateFeed flags only newer, official releases", () => {
	const newer = evaluateFeed("2.14.23", { version: "2.15.0", notes: " Fixes \n", downloadUrl: url("2.15.0"), size: 32094889 });
	assert(newer.available && newer.latest == "2.15.0" && newer.downloadUrl == url("2.15.0"), "newer release available");
	assert(newer.notes == "Fixes" && newer.size == 32094889, "notes trimmed, size kept");

	const same = evaluateFeed("2.14.23", { version: "2.14.23", downloadUrl: url("2.14.23") });
	assert(!same.available && same.latest == "2.14.23", "same version: up to date");

	const older = evaluateFeed("2.14.23", { version: "2.14.20", downloadUrl: url("2.14.20") });
	assert(!older.available, "older release ignored");

	const foreign = evaluateFeed("2.14.23", { version: "2.15.0", downloadUrl: "https://example.com/SimDeck.exe" });
	assert(!foreign.available && foreign.downloadUrl == null, "foreign download host ignored");

	// Today's live Sim Tuner feed must never be mistaken for a Sim Deck update.
	const simTuner = evaluateFeed("2.14.23", {
		version: "3.2.8",
		downloadUrl: "https://simtuner.com/api/update/download/3.2.8/windows/SimTuner-Setup-Windows.exe",
		size: 133150706,
	});
	assert(!simTuner.available, "Sim Tuner feed ignored");

	assert(!evaluateFeed("2.14.23", null).available, "no release configured");
	assert(!evaluateFeed("2.14.23", { version: "" }).available, "bad version");
	assert(evaluateFeed("2.14.23", { version: "2.15.0", downloadUrl: url("2.15.0") }).size == -1, "unknown size");
});

Deno.test("formatSize", () => {
	assert(formatSize(32094889) == "30.6 MB", formatSize(32094889));
	assert(formatSize(-1) == "", "unknown size blank");
});

Deno.test("notesToPlainText strips markdown markers", () => {
	const text = notesToPlainText("## Sim Deck 2.15.0\n\n\n\n- **Ball Speed** label\n* `Reset` to [defaults](https://x)\n");
	assert(text == "Sim Deck 2.15.0\n\n• Ball Speed label\n• Reset to defaults", JSON.stringify(text));
});
