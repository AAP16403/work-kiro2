# PLOUTO for Android

This is an Android shell around the existing Rust game. Combat, enemies, progression, saves,
rendering, and screens all come from `plouto_rs`; the Android build does not contain a second
game implementation. Landscape touch controls convert directly into the same `SimInput` used by
keyboard/mouse and gamepad on desktop.

## Build requirements

- Android Studio or Android SDK command-line tools with API 37 and Android Build Tools 36.
- Android NDK `28.2.13676358`.
- JDK 17 and Gradle 9.6.
- Rust targets `aarch64-linux-android` and `x86_64-linux-android`.
- `cargo-ndk` (`cargo install cargo-ndk`).

Open this `android` directory in Android Studio and build the `app` debug variant, or run
`gradlew.bat assembleDebug` from this directory. The wrapper downloads Gradle 9.6 on first use.
The Gradle build stages the existing art and font assets into the APK, excluding audio, then invokes
Cargo NDK for arm64 phones and x86_64 emulators. The debug APK is under
`app/build/outputs/apk/debug/`. A store or public release needs the owner's release signing key;
do not distribute a debug signing key as a production key.

For a single-device native build, adjust the ABI list in `app/build.gradle` to only
`arm64-v8a` or `x86_64`. User progress and settings are stored in Android app-private storage.

## Touch mapping

- Left floating stick: drag in the direction you want the ship to move.
- Right floating stick: aim; it fires when deflected beyond the shared aim threshold if Auto-fire
  is off, and otherwise keeps the current aim direction.
- Dash is a tap action. Boost is held while its touch is down. Ultra Overdrive supports both tap (Tier 1 Focused Ultra Laser) and hold (Tier 2–4 Overdrive waves) with dynamic radial charge rings.
- The Auto-fire chip and pause button sit in the top HUD safe area.
- Android Back pauses an active run; returning from the background also pauses and releases every
  held touch.
- Cooldown and charge rings read the live simulation values. Reduced motion is respected.
- The Settings header shows the game version and simulation rules. Both should match the Windows build when comparing combat and progression.

Android uses no audio backend or audio assets. The desktop audio implementation and gamepad
support remain target-specific to desktop.

## Current release status

The debug APK builds successfully for `arm64-v8a` phones and `x86_64` emulators. The generated APK
is `app/build/outputs/apk/debug/app-debug.apk`; it is signed with Gradle's debug key and is suitable
for local installation and sharing for review. The latest build adds density-aware combat rendering
and the PLOUTO launcher icon, but the tablet was disconnected from ADB before reinstall; the game has not been launched. Store
distribution still needs a release signing key and a gameplay/device pass.

The verified build used JDK 17, Android SDK Platform 37, Build Tools 36.0.0, NDK 28.2.13676358,
Gradle 9.6, and `cargo-ndk` 4.1.2. Set `JAVA_HOME` to JDK 17 and `ANDROID_HOME` to the SDK root
before running the wrapper if Android Studio has not set them for you.
