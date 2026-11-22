# App Icon Report

**Updated:** 2026-11-18  
**Status:** The PLOUTO icon is applied to the desktop window and Android launcher resources. Android packaging succeeds for both native ABIs.

## Artwork

- Created a square icon using the existing PLOUTO player pod and key art as visual references.
- Kept the pod's cyan-blue hull, dark visor, cyan eyes, amber antenna orb, underside thruster ring, and dimensional 3D silhouette.
- Used a restrained navy starfield with a cyan orbital arc and a small amber accent. The icon contains no text, so it stays clear at small launcher sizes.
- Source artwork: `assets/artwork/key-art/plouto-app-icon-art.png`.

## Desktop

- Replaced the existing `laser-gun_38685.ico` with the new icon at 16, 24, 32, 48, 64, 128, and 256 pixels.
- The existing Rust window setup loads this ICO through `load_window_icon()` and sets it as the desktop window icon.
- The Windows friend package carries the ICO beside `Plouto.exe`; the launcher reads it at runtime.

## Android

- The application manifest now sets both `android:icon` and `android:roundIcon`.
- Added adaptive icon layers for Android 8 and later. The transparent pod foreground is scaled into the centered safe area so circular and squircle masks retain the antenna and hull.
- Added bitmap fallback icons at mdpi, hdpi, xhdpi, xxhdpi, and xxxhdpi densities.
- The APK build reports the icon resource in its application metadata and includes `arm64-v8a` and `x86_64` libraries.

## Verification

- `android/gradlew.bat --no-daemon assembleDebug` passed after adding the launcher resources.
- `aapt dump badging` reports `res/mipmap-anydpi-v26/ic_launcher.xml` as the Android application icon.
- The desktop release script completed and validated both archives; the friend ZIP contains the same ICO as the source and release folder.
- APK: 50,624,315 bytes; SHA-256 `487515f7a101aaace37c2d1eb97280000bd03256768435ab87f16ffb958e2299`.
- Desktop ICO: 128,558 bytes; SHA-256 `e6cab6a3787f5667418397cc4aefae46785c93b00b80073d783ef1546716d088`.
- Friend ZIP: `release/Plouto_for_friend.zip` (37,943,517 bytes).
- ADB currently reports no connected device, so the APK could not be installed. The game was not launched. No gameplay testing was performed.

## Outputs

- Android APK: `android/app/build/outputs/apk/debug/app-debug.apk`.
- Desktop icon source: `laser-gun_38685.ico`.
- Android adaptive foreground: `android/app/src/main/res/drawable-nodpi/ic_launcher_foreground.png`.
