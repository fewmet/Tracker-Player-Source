# Tracker Player: source code

The source of [Tracker Player](https://trackerplayer.duckdns.org) and its apps, free software under the AGPL-3.0 (see `LICENSE`).
The apps are at https://github.com/fewmet/Tracker-Player-Desktop/releases.

| Folder | What it is |
|---|---|
| `site` | The page and its scripts, as the site sends them |
| `apple` | The iPhone and Mac apps (Swift) |
| `android` | The Android app (Kotlin) |
| `windows` | The Windows app (Rust). Its equalizer and mastering are in `windows/src/master` |
| `apple/Core/Sources/Master/master.c` | The equalizer and mastering, one engine for the site and all apps |
| `sound` | How that engine becomes `site/sound-engine.js` (`wasm.sh`), and its checks |
| `editor` | The page around `site/editor.js` in the phone apps. `tools/editor.py` puts it into them |

Source of version 2.2.0 for Windows, Mac, iPhone and Android, and the site of 31 December 2026.

## Build
- iPhone: `apple/Package.swift`, with Swift 6 and an iOS 18 SDK. `apple/project.yml` is for XcodeGen on a Mac.
- Windows: `windows/Build installer.bat`, with Rust, the Visual Studio build tools and Inno Setup 6. Three tests need saved data of an older version, which is not included.
- Android: `cd android && gradle assembleRelease`, with JDK 21 and the Android SDK. Set `TP_KEYSTORE` and `TP_KEYSTORE_PASSWORD` to sign it with your own key.
- Sound engine for the site: `sound/wasm.sh`.

## Thanks
- Mastering: [LabBand](https://github.com/Blueturboguy07/labband), AGPL-3.0, which takes its effects from [openDAW](https://github.com/andremichelle/openDAW). Changed for Tracker Player: written again in C, so that it runs in the browser and in the apps.
- The song editor has two layouts, one that works like LabBand and one like [LYNX SHARE](https://github.com/Ka1-S/LYNX-SHARE).
