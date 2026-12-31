/// <reference lib="deno.ns" />
// Regenerates src/lib/sim-presets.json from the bundled Golf Deck profiles.
//
//   deno run --allow-read --allow-write scripts/generate_sim_presets.ts [profile-dir ...]
//
// Defaults to simtuner/profiles. When several directories are given, later ones win for the same profile name
// (e.g. pass a newer profile set after the bundled one).

import { buildCatalog, type ProfileFile } from "./sim_presets.ts";

const dirs = Deno.args.length ? Deno.args : [new URL("../simtuner/profiles/", import.meta.url).pathname];
const profiles = new Map<string, ProfileFile>();
for (const dir of dirs) {
	for await (const entry of Deno.readDir(dir)) {
		if (!entry.isFile || !entry.name.endsWith(".json")) continue;
		const data = JSON.parse(await Deno.readTextFile(`${dir.replace(/\/$/, "")}/${entry.name}`));
		profiles.set(entry.name.slice(0, -5), { name: entry.name.slice(0, -5), keys: data.keys ?? [] });
	}
}

const catalog = buildCatalog([...profiles.values()]);
const out = new URL("../src/lib/sim-presets.json", import.meta.url);
await Deno.writeTextFile(out, JSON.stringify(catalog) + "\n");
// Since 2.16.15 the app reads the catalog at runtime from the private artwork resource.
await Deno.writeTextFile(new URL("../simtuner/artwork/sim-presets.json", import.meta.url), JSON.stringify(catalog) + "\n");
console.log(`Wrote ${out.pathname}`);
for (const sim of catalog.sims) console.log(`  ${sim.name}: ${sim.presets.length} presets${sim.icon ? "" : " (no icon)"}`);
console.log(`  General (from profiles): ${catalog.general.map((p) => p.title ?? p.uuid.split(".").slice(-2).join(".")).join(", ")}`);
console.log(`  ${catalog.images.length} unique images`);
