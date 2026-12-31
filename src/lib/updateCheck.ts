// Pure helpers for the Sim Deck update check (SB-18). No Tauri imports so they can be unit-tested with deno.
// Mirrors Sim Tuner's update contract: semver comparison (a prerelease sorts before its stable build),
// HTTPS download URLs on simtuner.com only, and any failure means "no update" rather than an error for the user.

export type UpdateFeed = {
	version: string;
	notes?: string;
	downloadUrl?: string;
	size?: number;
};

export type UpdateResult = {
	available: boolean;
	current: string;
	latest: string | null;
	notes: string;
	downloadUrl: string | null;
	size: number;
};

export const OFFICIAL_UPDATE_HOST = "simtuner.com";
export const OFFICIAL_DOWNLOAD_PATH = "/api/update/simdeck/download/";

type ParsedVersion = { core: [number, number, number]; pre: string[] };

export function parseVersion(text: string): ParsedVersion | null {
	const match = /^v?(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?$/.exec(text.trim());
	if (!match) return null;
	return { core: [Number(match[1]), Number(match[2]), Number(match[3])], pre: match[4] ? match[4].split(".") : [] };
}

/** Negative if a < b, 0 if equal, positive if a > b. Unparseable versions compare as equal (never "newer"). */
export function compareVersions(a: string, b: string): number {
	const pa = parseVersion(a),
		pb = parseVersion(b);
	if (!pa || !pb) return 0;
	for (let i = 0; i < 3; i++) {
		if (pa.core[i] != pb.core[i]) return pa.core[i] - pb.core[i];
	}
	if (!pa.pre.length || !pb.pre.length) return pb.pre.length - pa.pre.length;
	for (let i = 0; i < Math.min(pa.pre.length, pb.pre.length); i++) {
		const x = pa.pre[i],
			y = pb.pre[i];
		if (x == y) continue;
		const nx = /^\d+$/.test(x),
			ny = /^\d+$/.test(y);
		if (nx && ny) return Number(x) - Number(y);
		if (nx != ny) return nx ? -1 : 1;
		return x < y ? -1 : 1;
	}
	return pa.pre.length - pb.pre.length;
}

/** Only https://simtuner.com/api/update/simdeck/download/... .exe links are ever offered to the user. */
export function isOfficialDownloadUrl(url: string | undefined | null): boolean {
	if (!url) return false;
	let parsed: URL;
	try {
		parsed = new URL(url);
	} catch {
		return false;
	}
	return (
		parsed.protocol == "https:" &&
		parsed.hostname == OFFICIAL_UPDATE_HOST &&
		parsed.port == "" &&
		!parsed.username &&
		!parsed.password &&
		parsed.pathname.startsWith(OFFICIAL_DOWNLOAD_PATH) &&
		parsed.pathname.toLowerCase().endsWith(".exe") &&
		!parsed.pathname.includes("..")
	);
}

export function evaluateFeed(current: string, feed: UpdateFeed | null | undefined): UpdateResult {
	const none: UpdateResult = { available: false, current, latest: null, notes: "", downloadUrl: null, size: -1 };
	if (!feed || typeof feed.version != "string" || !parseVersion(feed.version) || !parseVersion(current)) return none;
	const latest = feed.version.trim().replace(/^v/, "");
	const result: UpdateResult = {
		...none,
		latest,
		notes: typeof feed.notes == "string" ? feed.notes.trim() : "",
		size: typeof feed.size == "number" && feed.size > 0 ? feed.size : -1,
	};
	// A newer version with a download link that isn't ours is ignored, like Sim Tuner's host allowlist.
	if (compareVersions(latest, current) > 0 && isOfficialDownloadUrl(feed.downloadUrl)) {
		result.available = true;
		result.downloadUrl = feed.downloadUrl!;
	}
	return result;
}

/** Release notes are markdown (like Sim Tuner's); show them as plain text: no #, ** or ` markers, bullets as •. */
export function notesToPlainText(markdown: string): string {
	return markdown
		.replace(/\r\n?/g, "\n")
		.split("\n")
		.map((line) =>
			line
				.replace(/^\s{0,3}#{1,6}\s+/, "")
				.replace(/^(\s*)[-*+]\s+/, "$1• ")
				.replace(/\*\*(.+?)\*\*/g, "$1")
				.replace(/`([^`]+)`/g, "$1")
				.replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
				.trimEnd(),
		)
		.join("\n")
		.replace(/\n{3,}/g, "\n\n")
		.trim();
}

export function formatSize(bytes: number): string {
	if (!(bytes > 0)) return "";
	return bytes >= 1024 * 1024 ? `${(bytes / (1024 * 1024)).toFixed(1)} MB` : `${Math.max(1, Math.round(bytes / 1024))} KB`;
}
