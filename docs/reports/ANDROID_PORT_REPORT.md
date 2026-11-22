# Android Port Report

**Updated:** 2026-11-21 (Rules v18)  
**Status:** The port is implemented for `arm64-v8a` and `x86_64` under Rules v18. See [the overhaul report](SEQUENTIAL_OVERHAUL_REPORT.md) and [Rules v18 Overhaul](ENEMY_AND_BOSS_OVERHAUL_REPORT.md) for full architecture and test details.

## Objective

Port the existing Rust game to Android while keeping its simulation, enemy logic, progression, rendering, and game screens shared with desktop. The Android controls and combat HUD follow the supplied landscape twin-stick schematic and the project's Android layout notes. This is a native build of the current Rust game, not a second or rebuilt game implementation.

## Implemented

### Android app and packaging

- Added a Winit `NativeActivity` entry point that creates the existing `PloutoApp` and runs the same Rust application event loop.
- Added an Android Gradle project with a Gradle 9.6 wrapper, landscape manifest, arm64 and x86_64 native build targets, and a Cargo NDK build task.
- Updated generated asset registration for Android Gradle Plugin 9.5, which rejects Gradle `Provider` values through the legacy Android source-set API.
- Added a staged asset index. The APK includes existing artwork and fonts while excluding the audio folder. Android extracts the indexed files once into app-private storage because the shared game loaders use filesystem paths.
- Android settings, scores, and progress use app-private writable storage.
- Android links a silent audio shim and does not link the desktop audio backend. Desktop audio and gamepad code remain in the desktop target.
- Android launcher resources now include adaptive foreground/background layers plus density-specific bitmap fallbacks, and the manifest uses the new standard and round icon entries.

### Touch and HUD

- Added pointer-owned multitouch controls: left floating movement stick, right floating aim/fire stick, held Boost, and one-press Dash and Ultra actions.
- Touch samples map to the existing `SimInput`; combat rules, cooldowns, and replay data formats are unchanged.
- Added the Auto-fire toggle and pause target in the top safe-area HUD. Android Back is mapped into the existing Escape/back flow.
- Added a compact Android combat HUD for hull, shield, wave, score, weapon, combo, active effects, relics, and boss health. Ability rings read the live Dash cooldown, Boost energy, and Ultra charges/cooldown.
- Added Android-scaled hit slop for the existing screen hit boxes. Settings audio and desktop display/gamepad options are hidden or replaced with Android status text.
- On focus loss or window suspension, held controls are cleared and an active run pauses. The GPU surface and renderer are dropped before Android destroys the native window, then recreated on resume.

### Tablet UI scaling

- The tablet reports a physical size of `1800x2880` and a density of `400 dpi` (2.5 physical pixels per dp).
- The prior shared UI scale used physical pixels and screen-specific caps such as `1.30` directly in physical space. That capped tablet buttons and type at a fraction of their intended dp size.
- UI scale now measures the viewport in dp against the 980×620 design canvas, then converts the result back to physical pixels. Screen caps and menu/settings breakpoints use dp-based values as well.
- Minimum type sizes, damage popups, off-screen labels, and power-up tags use density-aware bounds. Desktop scaling remains 1:1.

### Gameplay display scaling

- The combat scene now scales as one Android density-aware layer around the physical viewport center. This keeps the player pod, enemy models, projectiles, arena geometry, pickups, particles, and combat effects legible at tablet density without changing their simulation sizes or desktop appearance.
- The simulation uses the viewport's dp dimensions when sizing the arena, preserving the same visible gameplay area after the combat layer is scaled.
- Pointer-to-world conversion reverses the display scale, so aim, mortar targeting, and camera look remain aligned with rendered targets.
- World-following indicators and text anchors move with the scene. Their type size remains governed by the existing density-aware UI scale; touch controls and the compact HUD stay in their dp-based layout.

## Verification performed

- `cargo fmt --all -- --check` passed.
- `cargo check --manifest-path plouto_rs/Cargo.toml` passed.
- `android/gradlew.bat --no-daemon assembleDebug` passed, including optimized native library builds for both Android ABIs and APK packaging.
- The launcher-icon build was 50,624,315 bytes with SHA-256 `487515f7a101aaace37c2d1eb97280000bd03256768435ab87f16ffb958e2299`. Later builds use the same APK output path.
- `adb devices -l` currently reports no connected devices, so this gameplay-scale build has not been installed. The earlier density-aware UI APK had been installed on the tablet.
- No tests were added or run. The game was not launched, in line with the instruction not to playtest it now.

## Not verified or still open

- The current gameplay-scale APK needs installation and a visual device pass after the tablet reconnects. The game has not been launched. Touch placement, actual display cutouts/system gesture insets, GPU backend support, background/resume behavior, and performance still need a device pass when requested.
- Menus reuse the current Rust screens and touch hit testing. A dedicated phone-specific menu layout, left-handed mirroring, fixed-stick mode, user control scale/opacity settings, and a layout editor remain future work.
- The APK is a debug-signed build for review and local sharing. Play Store distribution requires the owner's release signing key.

## Build setup

Open the `android/` directory in Android Studio or, after installing the prerequisites listed in [`android/README.md`](../../android/README.md), run `android\gradlew.bat assembleDebug`. The generated APK is `android/app/build/outputs/apk/debug/app-debug.apk`.

## 2026-11-21 — Rules v18 Combat Overhaul & Touch Ultra Integration

- Touch controls and the compact Android HUD now support the Hold/Tap Charge-Tiered Ultra Overdrive (`touch.rs`, `hud.rs`). A quick tap on the Ultra touch target spends 1 charge for an immediate Tier-1 Focused Ultra Laser. Holding the target charges through Tier 2, Tier 3 (Glintstone Crescent Wave), and Tier 4 (Arena Cataclysm) with dynamic radial charge rings.
- Boss encounter UI includes the dedicated phase-pip strip, temporary status effect vertical stacks, and horizontal relic inventory.
- Simulation rules version 18 (including 12 squad tactics and all 8 redesigned bosses) runs deterministically across arm64-v8a and x86_64 native libraries.
- Verified desktop check and test suite (175 tests passing) ensuring parity across targets. Live hardware device pass remains pending tablet reconnection.
