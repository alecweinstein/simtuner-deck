# Building Sim Deck 2.14.15 from this source

This tag (2.14.15) is the GPL corresponding source for the Sim Deck 2.14.15 application,
plus the source of the bundled Sim Deck device plugin 0.11.3.

Sim Deck is based on OpenDeck by nekename (GPL-3.0-or-later), modified by Sim Tuner.
License: GPL-3.0-or-later. See LICENSE.md, NOTICE, CHANGES and THIRD-PARTY-LICENSES.md.

## What is not in this tree

The official installer also carried the paid Golf Deck profile pack (page layouts and key
artwork), the Golf Deck Strip companion plugin, and (from 2.14.7) the Sim Deck Sensors helper.
Those are separate works overlaid from a private pack when the official installer was built.
A build from this repository alone is a plain Sim Deck host: the app, the GPL OpenDeck Starter
Pack, and the GPL device plugin.

Pack artwork that the official build compiled in is replaced here by placeholders:
the 2.14.3 Golf Home fixture is signature-only, and where present the Actions library catalog
(sim-presets.json) is an empty catalog, it-eye-height-orange.json is [], and the 2.16.11
Golf Home mode icons are 1x1 placeholders.

## Build

1. Build the device plugin 0.11.3:

       cargo build --release --manifest-path plugins/opendeck-akp153/Cargo.toml --target x86_64-pc-windows-msvc

   Copy plugins/opendeck-akp153/manifest.json, NOTICE, CHANGES and assets/* into
   simtuner/akp153/st.lynx.plugins.opendeck-akp153.sdPlugin/, and the built
   opendeck-akp153.exe there as opendeck-akp153-win.exe.

2. Build the app (Windows, with Rust, Deno and the Tauri prerequisites):

       deno install
       deno task tauri build --bundles nsis

Without the private pack, src-tauri/build.rs skips the Golf Deck Strip plugin and logs a warning.
The official build overlaid the private pack and restored these resource entries in
src-tauri/tauri.conf.json:

    "../simtuner/profiles/": "golfdeck-profiles/",
    "../simtuner/sensors/": "sensors/",

See SOURCES.md on the simdeck-2.16.14-source branch for the list of published versions.
