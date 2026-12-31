# Building Sim Deck 2.16.14 from this source

This tag (`2.16.14`) is the GPL corresponding source for the Sim Deck 2.16.14
application that customers download, plus the source of the bundled Sim Deck
device plugin 0.11.3.

Sim Deck is based on OpenDeck by nekename (GPL-3.0-or-later), modified by Sim Tuner.
License: GPL-3.0-or-later. See LICENSE.md, NOTICE, CHANGES and THIRD-PARTY-LICENSES.md.

## What this tree contains

- The Sim Deck host application (Tauri/Rust backend in `src-tauri/`, Svelte frontend in `src/`).
- OpenDeck Starter Pack plugin source in `plugins/com.amansprojects.starterpack.sdPlugin/`.
- Sim Deck device plugin 0.11.3 source in `plugins/opendeck-akp153/` (GPL-3.0-or-later,
  based on opendeck-akp153 by Andrey Viktorov). Its LICENSE, NOTICE and CHANGES are included.

## What is not in this tree

The official installer also carries the paid Golf Deck profile pack (page layouts and key
artwork), the Golf Deck Strip companion plugin, and the Sim Deck Sensors helper. Those are
separate works overlaid from a private pack when the official installer is built, and they
are not part of this corresponding source. A build from this repository alone is a plain
Sim Deck host: the app, the Starter Pack, and the device plugin.

To keep that pack out of this repository, a few files that the official build fills with
pack data are placeholders here:

- `src/lib/sim-presets.json` is an empty catalog (`{"version":1,"images":[],"sims":[],"general":[]}`).
  The official build replaces it with the Actions library catalog generated from the bundled profiles
  by `scripts/generate_sim_presets.ts`.
- `src-tauri/assets/golf-home-2.14.3.json` is the signature-only 2.14.3 Golf Home fixture (no key artwork).
- `src-tauri/assets/it-eye-height-orange.json` is `[]`, and the two `src-tauri/assets/mode-*-2.16.11.png`
  files are 1x1 placeholders. The official build uses the earlier shipped key images there.

`.gitignore` lists the overlay paths so they are not committed here.

## Prerequisites

- Rust stable (1.87 or newer) with the target for the platform you build for.
  For the Windows installer built on Windows: the MSVC toolchain, and NSIS (Tauri downloads it if missing).
- Deno 2.x
- Tauri 2 prerequisites for your OS (on Windows, the WebView2 runtime; the installer embeds the bootstrapper).

## 1. Build the device plugin 0.11.3

From the repository root:

```bash
cargo build --release --manifest-path plugins/opendeck-akp153/Cargo.toml --target x86_64-pc-windows-msvc
```

Then place the plugin where the app build expects it:

```bash
dest=simtuner/akp153/st.lynx.plugins.opendeck-akp153.sdPlugin
mkdir -p "$dest/assets"
cp plugins/opendeck-akp153/manifest.json plugins/opendeck-akp153/NOTICE plugins/opendeck-akp153/CHANGES "$dest/"
cp plugins/opendeck-akp153/assets/* "$dest/assets/"
cp plugins/opendeck-akp153/target/x86_64-pc-windows-msvc/release/opendeck-akp153.exe "$dest/opendeck-akp153-win.exe"
```

The plugin manifest version must be 0.11.3.

## 2. Build the app

```bash
deno install
deno task tauri build --bundles nsis
```

The setup exe is written under `src-tauri/target/release/bundle/nsis/`.

Without the private pack, `src-tauri/build.rs` skips the Golf Deck Strip plugin and logs a warning.
Setting `SIMDECK_OFFICIAL=1` makes a missing strip plugin a build error, which is how the official
installer is built after the private pack is overlaid.

The GitHub Actions workflow `.github/workflows/windows-setup.yml` does the same two steps on
Windows: it builds `plugins/opendeck-akp153` and then the NSIS installer.

## Official installer

The official Sim Deck 2.16.14 installer is built from this source with the private pack overlaid
(profiles, key icons, strip plugin, sensors, and the generated Actions library catalog) and with
`SIMDECK_OFFICIAL=1`. The host source, Starter Pack source and device plugin source are the same.

### Resource entries for the official pack

In the official build, `src-tauri/tauri.conf.json` also bundles the private pack:

```json
"../simtuner/profiles/": "golfdeck-profiles/",
"../simtuner/sensors/": "sensors/",
```

Those two entries are left out of this public tree, because the directories are not here and the
bundler stops when a resource path is missing. Add them back only when the private pack has been
overlaid.
