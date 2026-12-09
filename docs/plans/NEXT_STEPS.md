# PLOUTO — Next steps and improvement suggestions

**Updated:** 2026-11-21 (Rules v18). Each item is re-checked against the source tree, test suite, and release builds.

Status key: ✅ done · 🟡 partly done · ⬜ open · ❓ decision needed.

**Snapshot:**
- The Rust game is on `main`.
- Replay rules version **18**.
- **175** `#[test]` functions: 140 in `plouto_rs/tests/` across 15 files, and 35 unit tests in `src/` (all passing, 1 ignored GPU check).
- Release profiling: `profile_sim` p95 = 864 µs at 112 actors; `profile_bosses` passes Waves 1–41 on Easy, Normal, and Hard with 0 timeouts.
- Desktop release binary: `target/release/plouto.exe`.
- Android project: `android/` packaging arm64 and x86_64 native libraries with density-aware UI and touch controls.
- The crate version is `0.1.0`.

---

## 1. Foundation

| # | Item | Status | Detail |
| --- | --- | --- | --- |
| F1 | **Put the Rust game in git** | ✅ done | Commit `8d917da` moved the game to the Rust workspace and archived the Python version; `d64707b` followed. Only doc edits are uncommitted at the time of writing. |
| F2 | **Working test suite** | ✅ done | 175 passing tests across 15 test suites, including dedicated coverage for squad tactics, Ultra combat, boss phase contracts, and enemy behaviors. |
| F3 | **CI** | 🟡 added, not yet run on GitHub | `.github/workflows/ci.yml` runs `cargo check --all-targets`, `cargo test -p plouto_rs --no-fail-fast`, and clippy on `windows-latest`. Clippy runs without `-D warnings` because about 78 style warnings remain. |
| F4 | **Formatter and linter** | ⬜ open | `rustup component add rustfmt clippy`, then one formatting-only commit. |
| F5 | **Version number** | ⬜ open | Still `0.1.0`. Bump to `0.2.0` for the Rules 18 milestone release. |
| F6 | **Scenario evidence for the 37-task plan** | ✅ done | Covered by 175 passing tests, `profile_sim`, and `profile_bosses` headless bot sweeps. |

## 2. Features ("next big leaps")

| # | Item | Status | Detail |
| --- | --- | --- | --- |
| L1 | **Gamepad support** | ✅ code · ⬜ hardware | See `docs/design/GAMEPAD.md`. Gilrs implementation complete; hardware validation pending. |
| L2 | **Verified online daily leaderboard** | ⬜ open | Daily records store seed, normalized modifiers, and deterministic replay hashing. |
| L3 | **Android build** | ✅ done | `android/` project with Gradle wrapper, `NativeActivity`, touch controls, compact HUD, and arm64/x86_64 packaging. |
| L4 | **Web build (WASM + WebGPU)** | ⬜ open | Lower priority now that Android is planned. It shares the platform abstraction work (storage, audio, assets) with L3, so do that abstraction once for both. |
| L5 | **Enemy AI, tactics, and boss overhaul** | ✅ done | 12 squad tactics (`sim/tactics.rs`), 4 active elite affixes, monotonic boss HP scaling, Hold/Tap Charge-Tiered Ultra Overdrive, and all 8 bosses redesigned. |
| L6 | **Achievements** | ✅ done · ❓ policy | 35 achievements. Open question: quit/abandoned runs count as runs. Count only runs with at least one kill or 30 s survived? |
| L7 | **Enemy models, hitboxes, animation** | ✅ done · 🟡 follow-ups | Models are split and reworked. The character render audit (`docs/reports/CHARACTER_RENDER_AUDIT.md`) then raised the presentation scale: enemies ×1.10, player ×1.055. Follow-ups are in §3. |
| L8 | **Desktop UI redesign** | 🟡 mockups | `docs/design/desktop_ui/desktop_ui_mockups.html` exists. Decide which parts to build alongside the Android layout system (Android plan §2). |
| L9 | **Power-up / RPG / mutator reference** | ✅ done | `docs/design/POWERUPS_RPG_MUTATORS.html`. Regenerate it when pickups, rewards or mutators change. |

## 3. Follow-ups from today's work

| # | Item | Status | Detail |
| --- | --- | --- | --- |
| U1 | **Human play session** | ⬜ open — most important | None of today's AI, boss, model, achievement or gamepad work has been played by a human. A 20-minute session per difficulty would catch what the tests can't: readability, feel, and the Spitter/Tank size changes. |
| U2 | **Stun, dodge, recovery and bank poses** | ⬜ open | `Enemy::attack_phase()`, `ai.dodge_active_left` and locomotion data now exist in the simulation. Pass them through `EnemyAnim` (`render/models3d/mod.rs`) and `render/world.rs`, then add the poses per enemy file. This suits one shared-inputs agent followed by per-enemy agents. |
| U3 | **Chaser exhaust glow colour** | 🟡 source-checked | The plume uses `Material::Accent`, which is `mix(body cyan [74,211,249], signature teal [120,244,219], 0.62)`, and the additive glow uses the teal signature (`render/models3d/mod.rs:699`, `:923`). Both are cyan-teal, so the orange mismatch is gone. Still needs a visual check. |
| U4 | **Brood Matriarch gait** | ⬜ check | `move_frac` was not written for the queen, so her walk ran at idle strength. Check against the current `bosses.rs`. |
| U5 | **Docs drift** | 🟡 ongoing | Rules versions moved from 8 to 13 today. Several docs still quote older versions as current (check `CHARACTER_ART_SPECIFICATIONS.md` radii and `GAME_IMPROVEMENT_PLAN.md` header lines). A small "docs freshness" checker could grep for `rules version N` and compare it with `replay.rs`. |
| U6 | **Crash report follow-up** | ⬜ open | The packaged-build crash that started the boss crash investigation has not been reproduced. Crash reports are now written to the player data folder; ask testers to send one if it happens again. |

## 4. Code health

| # | Item | Status | Detail |
| --- | --- | --- | --- |
| H1 | **Split very large files** | 🟡 partly done | `render/models3d` is split. Still large: `ui/screens.rs` about 4,000 lines · `render/world.rs` about 3,500 · `sim/step.rs` about 3,000 · `sim/behaviors.rs` about 2,500 · `ui/hud.rs` about 2,000 · `sim/bosses.rs` about 1,800 · `app.rs` about 1,800. Split each as a pure refactor with a golden-output check (the method that worked for the models). Start with `screens.rs`, since the Android and desktop UI work will touch it the most. |
| H2 | **Disk usage** | ⬜ open | `release/` is about 694 MB of mostly old review output. There is a stray `plouto_rs/target/` (about 2.3 GB) next to the workspace `target/`. Prune both. |
| H3 | **Role state split** | ⬜ open | This is WP-A's remaining half, in the AI plan. |
| H4 | **Rules-version churn** | ❓ decision | Seven bumps in one day invalidate every replay and daily record each time. Before L2 (leaderboards) ships, batch rule changes into planned releases. |

## 5. Out of scope by decision

- **Sound and music work.** Excluded by the roadmap. If that decision changes, audio feedback is the largest remaining "game feel" gain.
- **New blocking obstacles in the arena.**

## 6. Suggested order

1. **U1** play session. Then F5 version bump and a rebuild.
2. **F3/F4** CI and formatting, while the tree is quiet.
3. **H1** split `screens.rs`. That unblocks **L3/L8** (Android and desktop UI layout system).
4. **L5** remaining AI work and **U2** animation poses.
5. **L2** leaderboard, after **H4** is settled.
