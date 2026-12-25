# PLOUTO: Stellar Survival

PLOUTO is a fast arcade survival game set in a neon-lit arena. The active desktop game is written in Rust and uses `wgpu` for rendering, with a deterministic simulation for combat, runs, and replays.

**Website and downloads: [plouto-game.aap16403.chatgpt.site](https://plouto-game.aap16403.chatgpt.site)**

| Download | How to play |
| --- | --- |
| [Windows ZIP](https://github.com/AAP16403/work-kiro2/releases/latest/download/Plouto_for_friend.zip) | Extract the whole ZIP and open `Plouto.exe`. |
| [Android preview APK](https://github.com/AAP16403/work-kiro2/releases/latest/download/app-debug.apk) | Install the debug-signed APK. |

These links always point to the [latest release](https://github.com/AAP16403/work-kiro2/releases/latest). The [changelog](docs/reports/CHANGELOG.md) lists what changed.

## Run from source

Install the stable Rust toolchain, then run from the repository root:

```powershell
cargo run --bin plouto
```

On Windows, `run.bat` and `run_game.bat` launch the same game. `build_all.bat` creates the release folder at `release\Plouto`, the full Rust review archive at `release\Plouto.zip`, and the friend-ready player archive at `release\Plouto_for_friend.zip`. The review archive includes the Rust source, assets, design/report documents, and the complete archived Python base. The friend ZIP includes only the ready-to-run game, assets, icon, and player instructions. Both archives are staged and checked before the existing release set is replaced.

`run_game.bat` launches the packaged Rust game when a release build exists. Before the first package build, it falls back to `cargo run --bin plouto`. Each build refreshes both `Plouto.exe` and the compatibility name `Plouto-Open-Arena.exe` in the release folder. The archives include a SHA-256 manifest; the friend ZIP contains the game, assets, icon, player instructions, and a package-only manifest, but no progress or development reports.

For a public update, bump the package version in `plouto_rs/Cargo.toml`, update `Cargo.lock`, and push to `main`. The [download release workflow](.github/workflows/release.yml) tests and builds Windows and Android from that commit, checks their shared assets, and publishes both files together. The [website](https://plouto-game.aap16403.chatgpt.site) follows GitHub's latest release automatically. An interrupted release can be retried from the Actions tab.

## Controls

Every keyboard key below can be changed in Settings, under Controls.

| Action | Keyboard / mouse | Gamepad (Xbox layout) |
| --- | --- | --- |
| Move | WASD or arrow keys | Left stick |
| Aim and fire | Mouse and left click. F toggles auto-fire | Right stick aims (keeps its last aim when released); fire with right trigger, right bumper, or by pushing the right stick past halfway. Select toggles auto-fire |
| Dash | Space | A |
| Boost | Shift | Left trigger or left bumper |
| Ultra ability | Tap or hold Q or right click | Tap or hold Y |
| Pause / resume | Escape or P | Start |
| Navigate menus | Arrow keys and Enter | D-pad or left stick (held direction repeats); A confirms, B goes back, Start acts as Escape. B and Start do nothing on the main menu, so they cannot quit the game there. |

- Controllers that `gilrs` recognises (Xbox-style, PlayStation, and generic pads) are read through `gilrs`, with hot-plug detection and automatic switching between mouse/keyboard and gamepad. No specific model has been tested.
- Settings include Gamepad on/off, Vibration on/off, and Stick Deadzone (0.05 to 0.5, default 0.18). Rumble plays on player damage, death, boss phase changes and defeat, and large blasts. It is rate-limited and only runs while the gamepad is the active device.
- Some pads expose the triggers only as a stick-style axis; on those there is no analog trigger, so use the bumpers for fire and boost.
- Movement and aim follow the screen direction. A small stick deflection steers slowly. Pressing Dash up to 100 ms before it recharges queues the dodge. Dash and Ultra inputs survive brief combat freezes.
- Use Left / Right and Enter or the D-pad and A to choose Try Again or Main Menu after a run. The recap shows the final hit and a dodge tip.
- Automated tests cover stick direction, deadzones, menu repeat, button mapping and multitouch gestures. Physical controller and phone testing remain open.

## Android port

The `android/` project packages the existing Rust game; it does not contain a second game build. Android uses the same deterministic simulation and adds landscape twin-stick controls, live Dash/Boost/Ultra rings, automatic aim while one of them is in use, a density-aware touch HUD and menus, app-private saves, and silent audio. The control layout follows [`docs/design/ANDROID_LAYOUT_HYPOTHESIS.md`](docs/design/ANDROID_LAYOUT_HYPOTHESIS.md).

Open `android/` in Android Studio, or run `android\gradlew.bat assembleDebug` after installing JDK 17, Android SDK API 37 and Build Tools 36, NDK `28.2.13676358`, the Rust Android targets, and `cargo-ndk`. The current debug APK builds for arm64 phones and x86_64 emulators at `android\app\build\outputs\apk\debug\app-debug.apk` and includes density-aware combat rendering. The release workflow builds the public APK; recent versions have not been tested on a physical phone. A store release still needs the owner's release signing key. See [`docs/reports/ANDROID_PORT_REPORT.md`](docs/reports/ANDROID_PORT_REPORT.md).

## What’s in the game

- **A run has a goal.** Beat the wave 40 boss to win, then finish or carry on in endless mode. The run is saved after every wave and on Save & Quit; Continue on the main menu brings it back.
- **Choose your route.** After each boss, pick one of three sectors. Each of the 16 types has its own arena shape, rule and reward, and short events offer a choice between waves.
- **Shop.** Enemies pay scrap. The shop opens after every boss and once in the middle of each sector, with 53 items in four tiers, rerolls, locks and selling.
- **Six ships with four variants each.** Every variant changes how the ship plays. Flying a ship raises its mastery, which unlocks more variants.
- Dash through an attack for a Perfect Dodge: the dash is refunded and enemies slow down for a moment.
- Keep hitting a boss to fill its break gauge, then punish it while it is stunned. Each boss also has a named signature attack in phases II and III.
- Every level adds damage and hull, plus a choice of three cards: 20 mutations, 6 repeatable cores and 8 evolutions. Rare and Epic cards give 2 or 3 levels at once, and every fifth level is a milestone.
- The pause screen shows your ship's stats and where your damage comes from.
- **Families.** Cards, items, relics, ships and guns share six families. Points in a family strengthen its effects and pay bonuses at 3, 6 and 9, and the first family to reach 10 sets the run's doctrine, which changes how the ship fights.
- Take a mutation to level 3 with its partner to unlock an evolution. Reroll a draft with R (Y on a gamepad).
- Runs earn Stardust for 14 permanent upgrades in the Hangar, with a free respec. Daily Challenge runs ignore them.
- Between waves, hostile shots and floor hazards clear so you can collect salvage. The wave display counts down and previews scheduled bosses.
- Four open arena shapes—Circle, Donut, Cross, and Diamond—with clear interior lanes and no cover obstacles blocking player or enemy fire. Arena size can be set from 75% to 140%. Every five-wave sector shifts the arena circuit colors and pulses the rim on entry.
- 16 enemy types, each with its own movement and signature move, from Chasers that blink beside you to Sentinels that shield their squad and Burrowers that erupt from under the floor. After wave 10, waves have themes such as Siege. Enemies form squads that hold different sides of you, cut off your path and take turns to press, moving on curves instead of straight at you. They use 12 deterministic squad tactics (Phalanx, Pincer, Crossfire, Stalker Ambush, Swarm Encircle, etc.) and coordinate through the threat-budget attack director. Active elite affixes—Volatile, Shielded, Berserker, and Teleporter—introduce dynamic combat pressure.
- Ultra is rare: about one charge every three waves, mostly from bosses, elites and objectives. Taps cycle between Beam, Tri and Shock. At one or two charges, pressing fires immediately. With at least three charges, hold for 0.3 seconds to spend three on Wave or four on Cataclysm.
- Arena events create tactical openings: telegraphed meteors and solar flares hit enemy ships too, ranged enemies dodge imminent meteor strikes, and nebula clouds shield enemies that remain inside.
- Eight named bosses—Storm Sovereign, Prisma Overlord, Forge Warden, Brood Matriarch, Gorgon Juggernaut, Ocular Abyss, Origin Nexus, and Eclipse Archon—with health that rises with each boss wave and difficulty. Every boss features dedicated wave escorts, director-gated attack safety, distinct phase shifts, and telegraphed patterns. The in-game Field Guide explains each boss's counterplay.
- Guns found during a run have base timers of 5–20 seconds. Wave milestones drop weapons into the arena. Collecting the same gun again adds time and raises its mark, up to MK 5. When a timer expires, the Basic Gun returns, and each boss kill raises its mark.
- Damage, fire-rate and speed pickups are 12-second surges with three tiers. Repeat pickups add time to any timed power-up, up to twice its duration.
- After every boss, pick a temporary boon and a run reward from two drafts of three cards. The pool has 18 boons, 10 upgrades and 14 unique relics.
- Power-ups, boss-earned run relics, ships, mutators, daily runs, 35 achievements, replays, and persistent scores. Relics can pull salvage farther away, repair hull after a wave, or turn dash endings into a damaging phase pulse.
- The Hangar has an Achievements tab that lists every achievement with its category, your completion percentage, progress bars, and secret entries shown as "???". Game-over screens show new unlocks and up to two "almost there" progress lines.
- Shader-drawn fire, smoke, lightning, plasma and shockwaves, with attack warnings that fill before they strike.
- Animated menus, keyboard-focused settings navigation, buff countdown rings, boss phase feedback, remappable keys, settings in the pause menu, frame limit and view zoom, screen shake controls, reduced-motion options, and color-aware enemy palettes.

## Project layout

- `Cargo.toml` and `Cargo.lock` define the Rust workspace.
- `plouto_rs\src` contains the simulation (`sim`), rendering (`render`), audio, saves, interface (`ui`), and input (`input`: gamepad, button mapping, rumble, and button glyphs).
- `plouto_rs\tests` holds the headless integration tests; `plouto_rs\examples` holds the profiling, enemy-review and screenshot tools.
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

- The replay file records `SIMULATION_RULES_VERSION` (currently 31, defined in `plouto_rs\src\sim\replay.rs`). Replays recorded under older rules versions are rejected and must be recorded again.
- Saved runs work the same way: a save from other simulation rules cannot be continued and pays out its Stardust instead.
- Recordings include the daily date, runtime settings, resizes, auto-fire changes and each boss reward pick. Recording skips progress and leaderboard submissions. Replay verification never grants achievements.

## Development

Run the headless test suite from the repository root:

```powershell
cargo test -p plouto_rs
```

The suite covers simulation, squad tactics, Ultra combat, saves, achievements, bosses, enemies, rendering geometry, and UI behavior, recording, input and wave transitions. These tests do not open the game window. To additionally run the graphics check for every boss phase and personality on a real graphics adapter, use `cargo test -p plouto_rs --test boss_gpu -- --ignored --nocapture`.

Performance is tracked via headless release benchmarks:
- `cargo run --release -p plouto_rs --example profile_sim` measures fixed-step times and state checkpoints for five encounters, including a 112-actor stress test.
- `cargo run --release -p plouto_rs --example profile_bosses` measures boss encounters through wave 40 on all difficulties. The bot has extra hull to isolate encounter timing.

Unexpected Rust panics and fatal application errors append details to `crash.log` in the same data folder as your progress (normally `%LOCALAPPDATA%\Plouto` for installed builds).

Simulation changes must bump `SIMULATION_RULES_VERSION` (see the record and replay section above).

## Documentation

- [docs/README.md](docs/README.md) indexes every document in `docs/`, with one sentence on each and a suggested reading order for a new contributor.
- [docs/plans/ENEMY_AI_PLAN.md](docs/plans/ENEMY_AI_PLAN.md) is the work order for the enemy AI changes. Its section 0 lists the rules every change follows.
- [docs/reports/ENEMY_AND_BOSS_OVERHAUL_REPORT.md](docs/reports/ENEMY_AND_BOSS_OVERHAUL_REPORT.md) details the Rules v18 combat architecture, squad tactics, boss redesigns, and benchmarks.
- [docs/design/ENEMY_BEHAVIOR_SHEETS.md](docs/design/ENEMY_BEHAVIOR_SHEETS.md) documents exact timings, telegraphs, and tactics for all 10 regular enemies and 8 bosses.
- [docs/design/GAMEPAD.md](docs/design/GAMEPAD.md) and [docs/design/ACHIEVEMENTS.md](docs/design/ACHIEVEMENTS.md) describe the gamepad and achievement behavior in detail.
- [docs/reports/CHANGELOG.md](docs/reports/CHANGELOG.md) is the change history for the Rust crate.
