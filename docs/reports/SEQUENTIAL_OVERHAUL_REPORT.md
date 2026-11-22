# PLOUTO overhaul report

## 2026-11-20 — Combat HUD and Settings

- Android now puts Auto-fire under the hull readout. Wave and score keep their own space, and the weapon strip shows reload progress from the actual firing deadline. Dash and Ultra show available charges in addition to their recharge rings.
- The boss bar has a dedicated strip below the top controls. Temporary effects stack down from that strip, and relics fit the available width beneath them.
- Desktop now shows Dash charges and the next recharge beside the weapon meter, in the status slot previously occupied by the skin name.
- Android offscreen threat and pickup markers now use the scaled combat projection for visibility checks and draw inside the physical viewport. The aim reticle is drawn at its screen position.
- Settings uses a fitted frame with a header, columns, and a separate Back area. Android gives the space occupied by desktop-only controls to its gameplay and visual options. Arena scale changes on Android now use the same density-adjusted dimensions as run setup and window resize.

Desktop compilation passed. Visual review on both platforms remains open under the current no-gameplay-testing instruction.

## 2026-11-20 — Boss moves and encounter support

| Boss | Opening escorts |
| --- | --- |
| Storm Sovereign | Chaser on its wave 5 appearance |
| Prisma Overlord | Ranged on its wave 10 appearance |
| Forge Warden | Tank and Flyer |
| Brood Matriarch | Spitter and Swarm |
| Gorgon Juggernaut | Ranged and Spitter |
| Ocular Abyss | Charger and Ranged |
| Origin Nexus | Tank and Spitter |
| Eclipse Archon | Flyer and Chaser |

- Boss waves introduce one escort on waves 5 and 10 and up to two from wave 15 onward. Escorts use the normal spawn spacing and start with staggered attack cooldowns. Encounter rewards appear after the whole group is cleared.
- The attack director defers new regular attack commitments during a boss windup or active move, including the tick when the boss releases an attack. Escorts already in a windup finish their visible cue. Existing projectiles remain in play.
- Ocular Abyss stops at its committed firing point. Its last phase selects a wide fan against fast lateral movement or clustered fans against other movement. The warning shares the fan angle with the attack. Recovery gives the side beam warnings time to resolve.
- Origin Nexus uses paired pulse zones in its last phase against fast lateral movement. Each zone has its own warning, and arena clamping can drop the second zone if the gap would close.
- Eclipse Archon chooses a left or right sweep against a strafing player or a return sweep against a slower player in the final phase. The safe lane preview uses the same pattern as the volleys, and the return sweep has a longer opening beat.
- Waves 30, 35, and 40 now reliably introduce Ocular Abyss, Origin Nexus, and Eclipse Archon before repeat selection begins.
- Simulation rules advanced to version 15. Windows packaging passed with build ID `67ef189eb58b1a4c`. Android packaging passed for arm64 and x86_64 with APK SHA-256 `6efac40c536b1cded770291499d4634b1550ca1f3112e36135768dfa99087142`. ADB listed no connected device.
- A fresh rules-15 profile pair agreed across five scripted scenarios, including the authored Forge Warden wave. The profile comparison checks repeatability for those scenarios.
- Combat balance and readability in play remain unverified.

## 2026-11-20 — Squad and swarm tactics

- Squads with tanks and a supporting line spread their tanks across the front and give the supporting roles more depth. Squads without that screen split into two melee wings when at least four strikers survive, or set up ranged crossfire when at least three shooters survive. Mixed squads can use both wings and crossfire.
- Swarm subgroups now take turns. A subgroup must reach staging range and show a 0.48-second warning before it surges. Direct, intercept, and wide sweep groups commit to different targets, and each member uses a fixed lane offset. The same arena routing chooses the first route segment shown by the warning and followed by the surge.
- The player gets a marked route to dodge. Members stop driving forward when they reach their locked destinations, then pull back to regroup. Empty subgroups stop consuming attack windows.
- A busy boss or the player's post-hit grace period delays new surge commitments. A swarm already committing gets the melee approach window, so new melee attacks from regular roles wait. Ranged attacks still use the director's budget.
- Simulation rules advanced to version 16. The Windows release completed and the friend ZIP manifest identifies rules 16 and build ID `a46e5efb68333c6e`. The Android debug APK contains arm64 and x86_64 libraries and has SHA-256 `69fec2e8731dd04e6eac60dbe3424934f39beb3aa48ea8bcf587f901fb0bd6e2`.
- The two rules-16 headless profiles matched all 30 checkpoints across five scenarios. Live movement and balance remain unverified. ADB listed no connected device for installation.

## 2026-11-20 — Damage, crowd spacing, and weapon progression

- Standard shots and the laser pickup now start 10 world units ahead of the player instead of 40, so close targets are inside the firing path. Siege Mortar keeps its existing launch origin and landing calculation.
- Enemy beams, projectiles, traps, and contact now enter the same damage resolution before healing pickups. The strongest same-step hit wins regardless of whether it came from a beam or another source. Regular body hits give 0.18 seconds of grace. Swarm body damage is 6 and Tank body damage is 12, compared with 10 for other regular enemies.
- Enemy movement adds local clearance even when nearby enemies have matching velocities. Body overlap resolution leaves more room between neighbors, and full formation rows place excess enemies farther out rather than compressing the whole group into the same arc.
- The first wave clear equips Heavy Cannon. The next available permanent weapons unlock on entering waves 3, 5, 7, 9, 12, and 16. A popup names the new loadout. When a temporary weapon is active, the earned weapon becomes the one restored on expiry.
- From wave 7, a different pod up to two ranks below the current permanent weapon gives a temporary tactical swap while the permanent weapon is active. Weaker pods and duplicates still give salvage. An active temporary weapon can still be replaced by a higher-rank pod.
- Desktop compilation and Windows packaging passed. The Windows release identifies simulation rules version 17 and build ID `b78afe495702fe6e`. Two headless profiles matched all 30 checkpoints across five scenarios.
- The arm64 and x86_64 APK built and installed successfully on the tablet at 22:11 on November 20. APK SHA-256 is `0a916995e783aeaca17701cec16463a0d687d7bf939b671b0646c5c5575bb93d`. Live balance remains unverified.

## 2026-11-21 — Enemy, Elite, Boss & Ultra Overdrive Overhaul (Rules v18)

- **Monotonic Boss HP Curve & Pacing:**
  - Removed legacy doubled Wave-5 and Wave-10 boss health anomaly.
  - Implemented monotonic quadratic Boss HP curve: $\text{base\_hp}(w) = 720 + 78\cdot w + 4.8\cdot\min(w,45)^2 + 460\cdot\max(w-45,0)$, scaled by boss multiplier and difficulty factor (0.85 Easy, 1.00 Normal, 1.18 Hard). Progression on Normal scales smoothly from 1,230 (W5) to 13,133 (W40).
- **Hold/Tap Charge-Tiered Ultra Overdrive:**
  - Tap (< 0.30s): Instant Tier 1 Focused Ultra Laser (`>= 30%` boss max HP impact and screen-wide projectile clear).
  - Hold (>= 0.30s, 3 charges): Tier 3 Glintstone Crescent Wave (`UltraWave` arc cleaving projectiles, traps, cages, crystals + `>= 38%` boss max HP).
  - Hold (>= 0.30s, 4 charges): Tier 4 Arena Cataclysm (wipes non-boss enemies and arena hazards + `>= 67%` boss max HP).
  - Bypasses Tank `push_t` and Warden shield damage reduction.
- **Underused Regular Enemy Behaviors:**
  - Tank: 340u engagement range, smooth-turning turret, 2-round salvos during Armored Surge (`push_t`) or `PhalanxScreen`, 0.65× armor damage reduction.
  - Bomber: Predictive open-escape-pocket targeting using nearby squad pressure and arena edge normals.
  - Engineer: 0.85s retry pause before falling back to telegraphed 0.38s Arc-Bolt (225 u/s) when construction cap is reached.
  - Spitter: Reactive fan widening (4-shot fan against lateral strafing, 3-shot lane against straight kiting).
  - Swarmer: Synchronized 3-subgroup Surge dive (`ring_r = 14.0`) with clear lane telegraph lines and post-rush peel-back.
- **Active Elite Affixes (All 7 Types):**
  - Mender Backline Escort, Swift Slipstream Step, Shielded Aegis Recharge, Warden Bulwark Pulse, Volatile Desperation Surge, Splitter Mitosis Delay, and Reflector Capped Line Tell.
- **12 Squad Tactics (`sim/tactics.rs`):**
  - Hand-crafted tactical permutations dynamically adjust formation slots, target offsets, attack director bonus weights, and tactical links based on squad composition.
- **All 8 Bosses Redesigned:**
  - Storm Sovereign (W5), Prisma Overlord (W10), Forge Warden (W15), Brood Matriarch (W20), Gorgon Juggernaut (W25), Ocular Abyss (W30), Origin Nexus (W35), and Eclipse Archon (W40) feature dedicated opening escorts, director-gated attack safety, and multi-phase movesets.
- **Verification Evidence:**
  - Simulation rules bumped to **18**.
  - `cargo check -p plouto_rs --all-targets`: Passed with 0 errors, 0 warnings.
  - `cargo test -p plouto_rs --no-fail-fast`: **175 passed, 0 failed, 1 ignored** (adapter-dependent GPU check).
  - `cargo run --release -p plouto_rs --example profile_sim`: Passed (median 631.2 µs, p95 864.2 µs at 112 actors; p95 3.8 µs on Wave 15 boss).
  - `cargo run --release -p plouto_rs --example profile_bosses`: Passed full automated bot runs from Wave 1 to 41 across Easy, Normal, and Hard difficulties with monotonic progression and 0 timeouts.

## Remaining sequence

1. Gather human play feedback across both platforms for difficulty feel, control layout ergonomics, and visual telemetry readability.
2. Complete release signing configuration for Play Store distribution.
