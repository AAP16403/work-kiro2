# Storm Sovereign rework

Wave 5 now opens with the aimed lightning cage, then alternates it with Blink Tripwire. The final phase adds Spiral Storm to that rotation. Blink projectile colors advance independently, so firing a ring no longer skips the next cage.

| Phase | Fan spread | Parallel strikes | Perpendicular strikes |
| --- | ---: | ---: | ---: |
| 1 | 72° | 2 | 0 |
| 2 | 90° | 3 | 1 |
| 3 | 108° | 4 | 2 |

The cage and fan lock their aim at commitment and reach the arena rim. Faster players are led, and stationary targets get a lane through their position. Parallel warnings and released hazards use the same layout. The perpendicular cuts warn separately, with the second cut landing 0.42 seconds after the first. Blink Tripwire previews the same links that later electrify.

Storm Sovereign retains its original health and per-hit damage. The change advances simulation rules from 18 to 19.

## Headless comparison

The comparison uses the authored wave 5 encounter on Normal with the same three seeds, a railgun, and no manual Ultra. The stationary player fires from near the rim. The moving player fires while following an orbit around the rim. The diagnostic gives each player 1,000 hull to measure exposure through the full fight.

| Player | Rules 18 damage taken | Rules 19 damage taken | Rules 18 mean clear time | Rules 19 mean clear time |
| --- | ---: | ---: | ---: | ---: |
| Stationary | 34 / 6 / 28 | 48 / 68 / 48 | 12.71 s | 12.44 s |
| Moving | 14 / 20 / 14 | 34 / 33 / 14 | 13.92 s | 12.71 s |

Stationary damage rose from 22.7 to 54.7 per run. The moving player averaged 27.0 damage with the revised boss and cleared all three fights. These scripted runs measure exposure under the selected inputs. Live dodge readability and difficulty with an ordinary loadout remain open.

Five focused checks passed. They cover both move rotations, the 2/4/6 cage counts and actual fan geometry, rim coverage on all four arena shapes, a player moving to a gap before the lightning fires, and the Blink Tripwire links. Both existing boss phase interrupt checks passed. The game stayed unopened.

## Packages

- The Windows release ZIP passed packaging on rules 19, build ID `7c86791ff89aebfb`. Its two release profiles agreed across five scenarios.
- The Android APK packaged arm64 and x86_64 successfully. Its SHA-256 is `b5e35c1f154ee96f66e9006135d1d8f0518b123a438f6ae4f185f39c573fb426`. No tablet was connected for installation.

## Wider cage and screen-wide lightning follow-up

- Cage width now scales to 56%, 76%, and 90% of the arena radius across its three phases. The first rail stays on the committed target, and the other rails reach inward from the rim.
- A separately warned perpendicular strike crosses the arena in every phase, with two staggered cuts in the final phase. The cage now has 3, 4, and 6 lightning lanes. Active strikes show a bright, jagged bolt along the continuous damage line.
- Simulation rules advanced to 20. All five Storm Sovereign headless checks passed. They verify arena-scale width, shared warning and hit geometry, edge pressure, and a safe diagonal escape through the opening pattern.
- In the same three Normal runs, stationary damage was 62, 82, and 62. Moving damage was 20, 33, and 14. Mean exposure changed from 54.7 to 68.7 while stationary, and from 27.0 to 22.3 while moving. Live visual readability is unverified.
- Windows release `56d36c86224ad736` and the arm64/x86_64 Android APK passed packaging. The APK SHA-256 is `9a9d22e18ac2e571d0f57c4220a80f5f02ea4a1e94e9b272bef310c143ddf67c`. No tablet was connected for installation.
