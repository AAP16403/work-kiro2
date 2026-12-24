# PLOUTO documentation

This folder holds the plans, reports, and design notes for the Rust game. The game code lives in `plouto_rs\`; the earlier Python game lives in `archive\python`. Each document states its own evidence level. Most design notes are source audits and have not been checked in live play.

## Where to start

Read these in order when you join the project or pick up a new task:

1. `plans\ENEMY_AI_PLAN.md`, section 0 ("Rules every agent follows"). These rules apply to all work: determinism, the clock rules, bumping `SIMULATION_RULES_VERSION` for any change to simulation output, no panics in sim code, and owning only your files.
2. `reports\CHANGELOG.md`, the record of changes to the Rust crate, starting with the Unreleased section.
3. The design note for the system you are changing. The table below shows which one.

Working rule from the current plans: do not launch the game window. Headless `cargo test -p plouto_rs` and the profiling example are allowed.

| If you are working on | Read |
| --- | --- |
| Enemy movement, attacks, or formation | `design\ENEMY_BEHAVIOR_SHEETS.md`, then `plans\ENEMY_AI_PLAN.md` |
| A new enemy type, squads or positioning | `design\ADDING_ENEMIES.md` |
| Combat overhaul, boss attacks, or Ultra Overdrive | `reports\ENEMY_AND_BOSS_OVERHAUL_REPORT.md`, then `design\ENEMY_BEHAVIOR_SHEETS.md` |
| Timers, cooldowns, or Time Slow | `design\SIMULATION_CLOCKS.md` |
| Weapon damage or fire rate | `design\WEAPON_OUTPUT_LEDGER.md` |
| Wave composition, arena events, or difficulty | `design\LEVEL_DESIGN_AND_DIFFICULTY.md` |
| Character models or art | `design\CHARACTER_ART_SPECIFICATIONS.md` |
| Animation poses and timing | `design\ANIMATION_STATE_MAP.md` |
| Gamepad input, rumble, or glyphs | `design\GAMEPAD.md` |
| Achievements, progress, or unlocks | `design\ACHIEVEMENTS.md` |
| What has been done so far | `reports\ENEMY_AND_BOSS_OVERHAUL_REPORT.md`, then `reports\GAME_IMPROVEMENT_REPORT.md` |

## Plans

- `plans\NEXT_STEPS.md`: The current prioritized list of next steps and big leaps, with the status of each item (done, partial, open, or decision needed) and a suggested order.
- `plans\RPG_MUTATOR_IMPROVEMENT_PLAN.md`: The source-backed audit and implementation plan for pickups, boss rewards, permanent upgrades, weapon cadence, and run mutators. It records balance boundaries and release evidence.
- `design\POWERUPS_RPG_MUTATORS.html`: A historical rules-13 interactive snapshot of the pickup/reward/mutator audit. Use the RPG improvement plan and Rust source for current rules-14 behavior.
- `plans\GAME_IMPROVEMENT_PLAN.md`: The detailed roadmap for making the Rust game more readable, varied, and deliberate. Its status section records that source changes are in place for all 37 ledger tasks, and that sound is out of scope.
- `design\android_ui\android_ui_mockups.html`: HTML mockups of every Android screen (landscape touch). Open it in a browser. It has device presets, left-handed mode, and overlays for safe area, touch targets and stick zones. The current source port implements the baseline combat controls/HUD; the compact screen redesign and optional presets remain open.
- `design\desktop_ui\desktop_ui_mockups.html`: HTML mockups of a redesigned desktop UI for every screen. It has window-size presets and a keyboard/gamepad glyph toggle. Design only; not implemented.
- `plans\ANDROID_PLAN.md`: Android implementation roadmap. The pre-port audit is retained as historical context; the current source status and remaining UX/device work are listed at the top.
- `plans\ENEMY_AI_PLAN.md`: The enemy AI work order. Core typed roles, perception, attack director, formation v2, unified locomotion, 12 squad tactics, active elites, boss escorts/gating, and all 8 boss attack reworks are fully implemented and verified under Rules v18.

## Reports

- `reports\ENEMY_AND_BOSS_OVERHAUL_REPORT.md`: Comprehensive technical report for the Rules v18 combat overhaul: 10 enemy roles, 12 squad tactics, 4 active elites, monotonic Boss HP curve, Hold/Tap Charge-Tiered Ultra Overdrive, all 8 redesigned bosses, and performance benchmarks.
- `reports\SEQUENTIAL_OVERHAUL_REPORT.md`: Chronological log of the HUD, menu, combat, and boss overhaul sequence through Rules v18.
- `reports\GAME_IMPROVEMENT_REPORT.md`: Historical record of the initial Rust game improvement work, including the switch to Rust as the release target and the Python archive.
- `reports\ANDROID_PORT_REPORT.md`: Android port implementation, compile evidence, current limitations, and next steps.
- `reports\APP_ICON_REPORT.md`: Desktop and Android launcher icon artwork, resource packaging, and build evidence.
- `reports\CHANGELOG.md`: The changelog for the `plouto_rs` crate, following Keep a Changelog. Rules v18 section covers the complete enemy/boss/Ultra overhaul, squad tactics, and verification stats.

## Design

- `design\ENEMY_BEHAVIOR_SHEETS.md`: Behavior sheets, timings, telegraphs, and tactics for all 10 regular enemies, 7 elite affixes, and 8 reworked bosses under Rules v18.
- `design\WEAPON_OUTPUT_LEDGER.md`: Nominal damage output for each weapon at default settings, calculated from the formulas, before hit chance, armor, and upgrades.
- `design\SIMULATION_CLOCKS.md`: Which clock (`state.time`, `dt`, `enemy_dt`) each system uses, and when each one advances.
- `design\LEVEL_DESIGN_AND_DIFFICULTY.md`: The open-arena encounter direction, the authored wave templates for waves 1 to 20, arena events, and difficulty calibration.
- `design\CHARACTER_ART_SPECIFICATIONS.md`: The rules that keep the 3D characters faithful to the reference art, and the 3D presentation constraints.
- `design\ANIMATION_STATE_MAP.md`: How gameplay and enemy states map to animation poses and timing, including reduced-motion behavior.
- `design\GAMEPAD.md`: Gamepad support as implemented on 2026-11-17: supported controllers, bindings, menu navigation, settings, and rumble. Not tested on real hardware.
- `design\ANDROID_LAYOUT_HYPOTHESIS.md`: Landscape Android twin-stick and HUD layout based on the supplied schematic, with the baseline source implementation status recorded at the top.
- `design\ACHIEVEMENTS.md`: The 35 achievements as of 2026-11-17, with their definitions, settlement rules, and the skins they unlock.

## Research

- `research\GAME_SURVEY.md`, `research\ENEMY_MOVEMENT_SURVEY.md` and `research\ROGUELIKE_SURVEY.md`: How other games handle levelling, enemy movement, and shops, routes, ships and endings. Agents wrote them; many figures are unchecked.
