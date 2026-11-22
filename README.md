# PLOUTO: Stellar Survival

PLOUTO is a fast arcade survival game set in a neon-lit arena. The active desktop game is written in Rust and uses `wgpu` for rendering, with a deterministic simulation for combat, runs, and replays.

## Run the game

Install the stable Rust toolchain, then run from the repository root:

```powershell
cargo run --bin plouto
```

On Windows, `run.bat` and `run_game.bat` launch the same game. `build_all.bat` creates the release folder at `release\Plouto`, the full Rust review archive at `release\Plouto.zip`, and the friend-ready player archive at `release\Plouto_for_friend.zip`. The review archive includes the Rust source, assets, design/report documents, and the complete archived Python base. The friend ZIP includes only the ready-to-run game, assets, icon, and player instructions. Both archives are staged and checked before the existing release set is replaced.

`run_game.bat` launches the packaged Rust game when a release build exists. Before the first package build, it falls back to `cargo run --bin plouto`. Each build refreshes both `Plouto.exe` and the compatibility name `Plouto-Open-Arena.exe` in the release folder. The archives include a SHA-256 manifest; the friend ZIP contains the game, assets, icon, player instructions, and a package-only manifest, but no progress or development reports.

## Controls

| Action | Keyboard / mouse | Gamepad (Xbox layout) |
| --- | --- | --- |
| Move | WASD or arrow keys | Left stick |
| Aim and fire | Mouse and left click | Right stick aims (keeps its last aim when released); fire with right trigger, right bumper, or by pushing the right stick past halfway |
| Dash | Space | A |
| Boost | Shift | Left trigger or left bumper |
| Ultra ability | Q or right click (Tap: Tier-1 Shockwave; Hold: Tier 2–4 Overdrive) | Y (Tap: Tier-1 Shockwave; Hold: Tier 2–4 Overdrive) |
| Pause / resume | Escape | Start |
| Navigate menus | Arrow keys and Enter | D-pad or left stick (held direction repeats); A confirms, B goes back, Start acts as Escape. B and Start do nothing on the main menu, so they cannot quit the game there. |

- Controllers that `gilrs` recognises (Xbox-style, PlayStation, and generic pads) are read through `gilrs`, with hot-plug detection and automatic switching between mouse/keyboard and gamepad. No specific model has been tested.
- Settings include Gamepad on/off, Vibration on/off, and Stick Deadzone (0.05 to 0.5, default 0.18). Rumble plays on player damage, death, boss phase changes and defeat, and large blasts. It is rate-limited and only runs while the gamepad is the active device.
- Some pads expose the triggers only as a stick-style axis; on those there is no analog trigger, so use the bumpers for fire and boost.
- No automated test covers gamepad mapping, and gamepad support has not been tested on real hardware.

## Android port

The `android/` project packages the existing Rust game; it does not contain a second game build. Android uses the same deterministic simulation and adds landscape twin-stick controls, live Dash/Boost/Ultra rings, a density-aware touch HUD and menus, app-private saves, and silent audio. The control layout follows [`docs/design/ANDROID_LAYOUT_HYPOTHESIS.md`](docs/design/ANDROID_LAYOUT_HYPOTHESIS.md).

Open `android/` in Android Studio, or run `android\gradlew.bat assembleDebug` after installing JDK 17, Android SDK API 37 and Build Tools 36, NDK `28.2.13676358`, the Rust Android targets, and `cargo-ndk`. The current debug APK builds for arm64 phones and x86_64 emulators at `android\app\build\outputs\apk\debug\app-debug.apk` and includes density-aware combat rendering. It could not be reinstalled because no Android device is currently connected to ADB; the game has not been launched. A store release still needs the owner's release signing key. See [`docs/reports/ANDROID_PORT_REPORT.md`](docs/reports/ANDROID_PORT_REPORT.md).

## What’s in the game

- Four open arena shapes—Circle, Donut, Cross, and Diamond—with clear interior lanes and no cover obstacles blocking player or enemy fire. Every five-wave sector shifts the arena circuit colors and pulses the rim on entry.
- 10 enemy roles with distinct movement, prediction, telegraphs, and attack cycles. Enemies use 12 deterministic squad tactics (Phalanx, Pincer, Crossfire, Stalker Ambush, Swarm Encircle, etc.) and coordinate through the threat-budget attack director. Active elite affixes—Volatile, Shielded, Berserker, and Teleporter—introduce dynamic combat pressure.
- Hold/Tap Charge-Tiered Ultra Overdrive: tapping triggers an immediate Tier-1 Shockwave (~30% boss max HP impact and screen-wide projectile clear), while holding charges through Tier-2 Empowered Wave, Tier-3 Nova Burst, and Tier-4 Cataclysm Overdrive.
- Arena events create tactical openings: telegraphed meteors and solar flares hit enemy ships too, ranged enemies dodge imminent meteor strikes, and nebula clouds shield enemies that remain inside.
- Eight named bosses—Storm Sovereign, Prisma Overlord, Forge Warden, Brood Matriarch, Gorgon Juggernaut, Ocular Abyss, Origin Nexus, and Eclipse Archon—scaled monotonically across all difficulties (1,230 to 13,133 HP on Normal). Every boss features dedicated wave escorts, director-gated attack safety, distinct phase shifts, and telegraphed patterns. The in-game Field Guide explains each boss's counterplay.
- Weapon upgrades, power-ups, boss-earned run relics, skins, mutators, daily runs, 35 achievements, replays, and persistent scores. Relics can pull salvage farther away, repair hull after a wave, or turn dash endings into a damaging phase pulse.
- The Hangar has an Achievements tab that lists every achievement with its category, your completion percentage, progress bars, and secret entries shown as "???". Game-over screens show new unlocks and up to two "almost there" progress lines.
- Animated menus and effects, keyboard-focused settings navigation, buff countdown rings, boss phase feedback, screen shake controls, reduced-motion options, color-aware enemy palettes, and configurable display settings.

## Project layout

- `Cargo.toml` and `Cargo.lock` define the Rust workspace.
- `plouto_rs\src` contains the simulation (`sim`), rendering (`render`), audio, saves, interface (`ui`), and input (`input`: gamepad, button mapping, rumble, and button glyphs).
- `plouto_rs\tests` holds the headless integration tests; `plouto_rs\examples` holds the profiling and enemy-review tools.
- `assets` holds the fonts and sound files shared with the game.
- `docs` holds the plans, reports, and design notes for the Rust game. See [docs/README.md](docs/README.md).
- `archive\python` preserves the earlier Python desktop game, browser version, tests, tools, and design notes.
- Development runs keep `progress.json`, `user_settings.json`, and `high_scores.json` beside the Rust workspace. Installed Windows builds use `%LOCALAPPDATA%\Plouto`; the first run copies any matching legacy portable files into that folder without deleting the originals. Set `PLOUTO_PORTABLE=1` to keep data beside the executable, or set `PLOUTO_DATA_DIR` to choose another writable folder.

The Python game is kept as a historical archive; Rust is the launch and release target.

## Record and replay

```powershell
cargo run --bin plouto -- --record run.json
cargo run --bin plouto -- --replay run.json
```

Use `--help` to see command options. Replays verify the deterministic simulation result recorded in the file.

- The replay file records `SIMULATION_RULES_VERSION` (currently 20, defined in `plouto_rs\src\sim\replay.rs`). Replays recorded under older rules versions are rejected and must be recorded again.
- A recorded run (`--record`) does not write progress. A replay (`--replay`) never grants achievements.

## Development

Run the headless test suite from the repository root:

```powershell
cargo test -p plouto_rs
```

The suite covers simulation, squad tactics, Ultra combat, saves, achievements, bosses, enemies, rendering geometry, and UI behavior (175 tests passing, 0 failed, 1 ignored adapter-dependent GPU check). These tests do not open the game window. To additionally run the graphics check for every boss phase and personality on a real graphics adapter, use `cargo test -p plouto_rs --test boss_gpu -- --ignored --nocapture`.

Performance is tracked via headless release benchmarks:
- `cargo run --release -p plouto_rs --example profile_sim` verifies the 60 Hz budget (median ~631 µs, p95 864 µs at 112 actors; p95 3.8 µs on Wave 15 boss).
- `cargo run --release -p plouto_rs --example profile_bosses` executes full headless bot runs across Waves 1 to 41 on Easy, Normal, and Hard difficulties with monotonic HP scaling and 0 timeouts.

Unexpected Rust panics and fatal application errors append details to `crash.log` in the same data folder as your progress (normally `%LOCALAPPDATA%\Plouto` for installed builds).

Human play-testing has not been done for the recent gamepad, achievement, and enemy work. The achievement and simulation behavior is covered by the headless tests above. The gamepad code has source review only, because no automated test covers it.

Simulation changes must bump `SIMULATION_RULES_VERSION` (see the record and replay section above).

## Documentation

- [docs/README.md](docs/README.md) indexes every document in `docs/`, with one sentence on each and a suggested reading order for a new contributor.
- [docs/plans/ENEMY_AI_PLAN.md](docs/plans/ENEMY_AI_PLAN.md) is the work order for the enemy AI changes. Its section 0 lists the rules every change follows.
- [docs/reports/ENEMY_AND_BOSS_OVERHAUL_REPORT.md](docs/reports/ENEMY_AND_BOSS_OVERHAUL_REPORT.md) details the Rules v18 combat architecture, squad tactics, boss redesigns, and benchmarks.
- [docs/design/ENEMY_BEHAVIOR_SHEETS.md](docs/design/ENEMY_BEHAVIOR_SHEETS.md) documents exact timings, telegraphs, and tactics for all 10 regular enemies and 8 bosses.
- [docs/design/GAMEPAD.md](docs/design/GAMEPAD.md) and [docs/design/ACHIEVEMENTS.md](docs/design/ACHIEVEMENTS.md) describe the gamepad and achievement behavior in detail.
- [docs/reports/CHANGELOG.md](docs/reports/CHANGELOG.md) is the change history for the Rust crate.
