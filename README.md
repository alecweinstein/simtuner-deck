# Sim Deck

White-label desktop app for a Sim Tuner golf-sim controller on compatible 15-key LCD decks (15 LCD keys plus a side LCD strip). One per-user Windows NSIS setup installs the app, the device plugin, the strip plugin, and the Golf Deck profiles.

Sim Deck is based on OpenDeck by nekename (GPL-3.0-or-later), modified by Sim Tuner, 2026-11-16.
Source: https://github.com/alecweinstein/simtuner-deck

Sim Tuner (simtuner.com) is a separate closed-source application. None of its code is in this repository.

The config directory is `%APPDATA%\com.simtuner.deck`, so this install can sit next to stock OpenDeck.

## Install

Download the `Sim Deck` setup `.exe` from [GitHub Releases](https://github.com/alecweinstein/simtuner-deck/releases). The installer is per-user, embeds the WebView2 bootstrapper, adds a Start Menu shortcut and a desktop shortcut named Sim Deck, and launches the app when it finishes. It does not install a driver. The AKP153E is plain HID. Installing over the 2.14.2 "Sim Tuner Deck" build removes that install, its shortcuts, and its autostart entry. Config stays in `%APPDATA%\com.simtuner.deck`.

The first time a compatible 15-key LCD deck (for example `0300:1010`, or rev. 2 `0300:3010`) is seen with no profiles, the app copies every bundled Golf Deck profile into that device's profile folder and selects Golf Home. On a later profile pack, missing pages are added. Golf Home is replaced when its keys still match the 2.14.3 layout (or the current bundled layout), even if OpenDeck has rewritten the file. If you changed Golf Home, that page is kept and the new sim buttons are filled into slots you left empty. Any other existing profile is left as it is.

## What is bundled

- OpenDeck Starter Pack (Simulate Input, Switch Profile), built from the sources in `plugins/`
- Golf Deck strip plugin, `com.simtuner.golfdeck.strip`
- Sim Deck device plugin 0.11.3, built from the sources in `plugins/opendeck-akp153/` of the public source repository (https://github.com/alecweinstein/simtuner-deck/tree/2.16.15/plugins/opendeck-akp153). The device is shown as Sim Deck. The profile folder id is unchanged.

Profiles and icons live under `simtuner/`.

## Defaults

Start at login is on. The login launch uses `--hide`, so the window stays in the tray. Run in background is on. Elgato devices are disabled. There is no Aptabase telemetry, no upstream update check, and no star/donate prompt. `streamdeck://` is not registered.

## Build the Windows setup

The GitHub Actions workflow `.github/workflows/windows-setup.yml` builds the AKP153 plugin from the pinned commit, then builds the NSIS `.exe` on tag pushes matching `v*` or `simtuner-*`, and on `workflow_dispatch`. It uploads the exe as an artifact and, on a tag, attaches it to a GitHub Release.

Authenticode signing runs only when secrets are present:

- `WINDOWS_CERTIFICATE` (base64 PFX) and `WINDOWS_CERTIFICATE_PASSWORD`, or
- Azure Trusted Signing: `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`, `AZURE_SIGNING_ENDPOINT`, `AZURE_SIGNING_ACCOUNT`, `AZURE_SIGNING_PROFILE`

Local build, from a Windows machine with Rust, Deno, and the usual Tauri prerequisites:

```bash
deno install
deno task tauri build --bundles nsis
```

The setup exe is written under `src-tauri/target/release/bundle/nsis/`.

## License

GPL-3.0-or-later. See `LICENSE.md`, `NOTICE`, `CHANGES`, and `THIRD-PARTY-LICENSES.md`. Those files are also copied into the install directory.
