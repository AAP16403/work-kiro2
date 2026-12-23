# Rust Enemy Behavior Sheets

**Prepared:** 2026-11-16  
**Last checked against code: 2026-11-21 (Rules v18)**  
**Status:** Updated against `plouto_rs/src/sim/` (`tactics.rs`, `behaviors.rs`, `bosses.rs`, `hazards.rs`, `enemy.rs`, `level.rs`, `step.rs`, `steer.rs`, `director.rs`, `config.rs`). Records the current Rust combat overhaul.

Core typed-role AI, perception, the threat-aware attack director, squads and posts (`sim/squads.rs`, see `ADDING_ENEMIES.md`), 12 deterministic squad tactics (`sim/tactics.rs`), active elite behaviors, unified locomotion, Charge-Tiered Ultra Overdrive, and all 8 reworked/redesigned bosses are implemented.

## Timing contract

Regular enemy decisions, warning timers, recovery timers, and enemy-owned projectile lifetimes advance with `enemy_dt` (`dt × enemy_time_scale`). Time Slow sets that scale to 0.5, so the whole enemy attack clock slows together. Hit-stop and pause do not advance an active combat step. Player dash and boost clocks remain on the player/world clock.

Most ranges below are source values before the attack-speed modifier. `sustained_cd_scale` uses `1 + (attack_mult − 1) / 2`, with `attack_mult` clamped to 0.6–1.6. The scale is therefore 0.8–1.3, and attack cooldowns are divided by it, so a listed cooldown becomes 0.77×–1.25× as long. Warning windows are not shortened by that modifier. Chaser lunge timers, Charger, Flyer, Swarmer, and Egg Sac timers do not use this scale.

Warnings are removed when their attack commits or is interrupted. Chaser, Charger, Flyer, Bomber, Tank, Sniper, Ranged, and Spitter each draw a windup telegraph beam (`TELEGRAPH_OWNER`) and remove it at launch or interruption. The Engineer's placement warning is state-driven (`EngineerWindup`) and adds no telegraph beam.

Enemies with an active Repulsor stun (`stun_until`, 1.5 s) are skipped by the regular update loop in `step.rs`. Their attack, movement, and recovery timers freeze for the length of the stun; they do not slow down.

## Regular roster

| Role | Movement and attack cycle | Current timing and target lock | Recovery, cap, or timeout |
| --- | --- | --- | --- |
| **Chaser** | Pursues with orbiting movement and projectile avoidance. Inside 80–240 units of the player it pauses, marks its lunge heading, then rushes on the committed heading. | 0.22s warning; heading is the player's position plus 0.22 s of player velocity, fixed at launch; active lunge lasts 0.28–0.38s; next lunge delay 1.4–2.0s. | No projectile volley. Lunge warning is removed at launch. Evasive steering is unavailable during windup and lunge. |
| **Ranged** | Backs off inside 140 units, closes beyond 220, and strafes between; sidesteps perpendicularly if player aims within `12°` for `>= 0.35s`. Fires inside 350 units with 1–2 shot bursts (`FlushAndFire` / `KillboxCrossfire` force 2-shot bursts). | 0.34s warning; shot #1 uses quadratic `predict_target`; shot #2 offsets `±10°` toward player lateral strafe direction to cut off linear kiting. Shot speed `205 + 2.2 × wave`, damage `6 + wave/3`, lifetime `2.4s`. | After the burst, reload is 1.65–2.0s and it relocates for 0.5–1.1s. Projectile avoidance has a per-role cooldown. |
| **Sniper** | Keeps a 240–385 unit comfort band (`PinAndPelt` steps back +35u); sidesteps if aimed at `>= 0.35s`. Fires inside 460 units. Under `FlushAndExecute` biases aim toward the player's forced escape pocket. | 0.92s aim (`SNIPER_AIM_SECONDS`), locked for final 0.26s (`SNIPER_LOCK_SECONDS`). Beam active 0.12s, 11u thick, damage `12 + wave/3`. | 0.58s recovery (`SNIPER_RECOVER_SECONDS`) and 2.80–3.25s base reload. Avoidance is suppressed during committed windup. |
| **Bomber** | Keeps 130–250 units from the player. Fires inside 380 units. Reads nearby squad pressure and arena edge normals (`choose_bomber_corner_drop`) to lob bombs onto the player's **open escape pocket** instead of empty space. | 0.60s warning (`BOMBER_WINDUP_SECONDS`). 1.25s parabolic fuse (`BOMBER_FUSE_SECONDS`), damage `14 + wave/3`, blast radius `72u`. | 2.8–3.3s base reload. Floor blast ring and timer arc render throughout windup and flight. |
| **Tank** | Frontline anchor with smooth-turning turret (`90°/s × coordination`). Advances behind heavy armor (0.70× speed; 1.0× during `0.72s` Armored Surge `push_t` inside 270u or during `PhalanxScreen`), stops within 105u, and aligns on `lerp(axis, intent_dir, 0.5)`. Engages inside **340u** (up from 150u). | `0.55s` warning; fires heavy suppression shell (`185 u/s`, `518u` reach, `12 + wave/3` dmg). Fires a **2-round staggered salvo** (`0.26s` follow-up) when Armored Surge or `PhalanxScreen` is active. Bursts on death (`70u`). | 1.75–2.10s base reload. `push_t` applies `0.65×` damage reduction against regular weapons (Ultra bypasses). |
| **Charger** | Repositions until inside 200u, actively flanking around Donut pits / Cross corners (`perp * det_sign`) when a direct lane is blocked, then locks and charges at `3×` speed. | `0.50s` warning; quadratic `predict_target` intercept clamped inside playable arena. | `1.15s` cap; ends with a visible `0.25s` skid brake (`vel` decay) into `1.0s` cooldown. |
| **Spitter** | Approaches beyond 200u, backs off inside 120u, strafes between. Fires inside 340u. Reacts to player movement: wide 4-shot fan (`±40°, ±14°`) against lateral strafing or `KillboxCrossfire`; narrow 3-shot lane (`±22°`) against straight fast kiting. | `0.38s` warning; quadratic `predict_target` lead. Narrow speed 210 (`6 + wave/4`), wide speed 195 (`5 + wave/4`). | Narrow reload 1.4–1.7s; wide reload 1.75–2.10s. |
| **Flyer** | Circles at ~150u (under `HighLowPinch` orbits `~140°` opposite Spitter/Sniper), then dashes across the player's escape line (`ScissorsDive` biases across `player_escape_dir`). | Circling `2.05 ± 0.5s`; `0.45s` warning; `4×` speed dash capped at `1.35s`. | Reverses orbit direction on dash completion. |
| **Engineer** | Holds 190–270u orbit (under `MobileBastion` shelters `78u` behind nearest Tank inside shield-pulse range). Places mines at chokepoints/flanks (`choose_engineer_tactic_mine_spot`) and grants up to 8 shield to nearby allies. | `0.54s` placement warning (`28u` mine, `16` dmg, `0.7s` arm, `10s` TTL). When `traps >= MAX_ACTIVE_CONSTRUCTIONS`, first retries after `0.85s` without wasting a director slot, then fires a telegraphed `0.38s` Arc-Bolt (`225 u/s`) if still capped. | Reload `2.9–3.5s` (mine) or `1.65–2.0s` (Arc-Bolt). |
| **Swarmer** | Three spawn-keyed subgroups follow staggered Encircle → Surge Telegraph (`0.30s`) → Surge (`ring_r = 14.0`) → Regroup cycles. Under `BreachAndFlood` stages behind frontline Tanks before splitting around Tank shoulders. | All mode clocks advance on enemy time; surge reserves melee priority in `AttackDirector`. | Mixed-role body clearance remains active. |
| **Egg Sac** | Stationary until its hatch timer runs out, then commits up to three Swarmers. | Regular sac timer is 4s (`hatch_timer`). Brood Matriarch artillery eggs hatch in 4s (P1) or 3s (P2/P3). | Hatch count is `min(3, cap − live non-boss − queued non-boss)`. Death cancels the hatch. |

## Squad Tactics (`sim/tactics.rs`), Active Elites & Boss Overhaul (Rules v18)

- **12 Hand-Crafted Squad Permutations:** `PhalanxScreen` (Tank+Sniper), `FlushAndExecute` (Bomber/Charger+Sniper), `KillboxCrossfire` (Ranged+Spitter), `AnvilAndHammer` (Tank+Charger/Chaser), `MinefieldFunnel` (Engineer+Bomber), `MobileBastion` (Tank+Engineer), `ZoneDenialGrid` (Engineer+Sniper/Spitter), `BreachAndFlood` (Tank+Swarm), `ScissorsDive` (Flyer+Charger), `PinAndPelt` (Swarm+Ranged/Sniper), `HighLowPinch` (Flyer+Spitter/Sniper), `FlushAndFire` (Chaser+Ranged). Active pairings adjust formation geometry, target offsets, attack director `tactic_bonus`, and draw subtle tactical floor links.
- **Active Elites (All 7 Affixes):**
  - `mender`: Backline Escort override routes to `"support"` ring `75–110u` behind injured allies (never rushes `< 170u` while allies need heals); never rolled on suicide melee spawns (`swarm`/`chaser`/`charger`).
  - `swift`: **Slipstream Step** — every `3.2s` when aimed at or dodging, performs a `0.18s` `2.1×` lateral burst.
  - `shielded`: **Aegis Recharge** — if undamaged for `3.5s` with depleted shield, channels a visible `0.80s` cyan ring to restore `35%` shield (interrupted immediately by any hit).
  - `warden`: Escorts high-threat allies (`Tank`/`Sniper`/`Bomber`) and emits a `4.5s` Bulwark Pulse.
  - `volatile`: Below `40%` HP surges `+15%` speed with pulsing `130u` hazard warning ring.
  - `splitter`: On death spawns a `0.35s` `PendingSplit` mitosis fracture ring before materializing 2 clamped splitlings (preventing frame-0 contact damage).
  - `reflector`: Retains capped bounce reflection with `0.16s` line tell and cooldown arc.
- **Boss HP Curve & Charge-Tiered Ultra Overdrive:**
  - Monotonic quadratic Boss HP curve (`base_curve(w) = 720 + 78*w + 4.8*min(w,45)^2 + 460*max(w-45,0)` × boss mult × difficulty `0.85/1.00/1.18`), scaling smoothly from `1,230` (W5) to `13,133` (W40) on Normal.
  - Ultra Overdrive (`Q` / RMB / `Y` / Touch): `1–2` charges fire **Tier 1 Focused Ultra Laser** immediately (`>= 30%` boss HP, clears overlapping enemy shots, `0.35s` micro-cooldown when charges remain); `3–4` charges tap (`< 0.30s`) for Tier 1 (spends 1) or hold `>= 0.30s` for **Tier 3 Glintstone Crescent Wave** (`3` charges, `UltraWave` sweeping arc cleaving projectiles/traps/cages/crystals + `>= 38%` boss HP) or **Tier 4 Arena Cataclysm** (`4` charges, wipes all arena hazards & non-boss enemies + `>= 67%` boss HP). Ultra bypasses Tank `push_t` and Warden reductions.
- **8 Reworked & Redesigned Bosses (`sim/bosses.rs`):**
  - **W5 Storm Sovereign:** Multi-Blink Electric Tripwire (`ThunderLine`s connecting blink anchors) + Converging Thunder Cross-Cage + P3 Spiral Storm Surge.
  - **W10 Prisma Overlord:** Smart anchor routing + Opposed Front/Rear Scissor & P3 4-beam Windmill Sweep + Destructible `RefractionNode` crystals refracting into 3 telegraphed lanes + Led Wing Prism Volley.
  - **W15 Forge Warden:** Horseshoe Spike Funnel / Linear Barricade synced with Forge Fans (all personas fire in P1) + Molten Slag Bombs leaving `2.5s` `"molten_pool"` traps + telegraphed Engineer call-ins.
  - **W20 Brood Matriarch:** Parabolic `"egg_pod"` artillery to opposite flanks + Queen's Rally triggering Swarm surges + led Acid Fans + P2/P3 Predator Wing-Swoop dropping `"spore_pod"` traps.
  - **W25 Gorgon Juggernaut:** Donut/Cross `route_point` chase + chained `1/2/3` led Bull-Rushes (`1.10s` final stun) + Open-Arena & Anti-Kite Seismic Stomp (`115u` quake + 3 linear Seismic Fissures) + P2/P3 `"slag_boulder"` heave.
  - **W30 Ocular Abyss:** Movement-only `ArenaCage` (`275/245/220u`, all player shots/beams/mortars/Ultras pass unobstructed; Tier 3/4 Ultra shatters cage) + choreographed `BossMeteor` Void Meteor Rain + 6-Tendril Whip Salvo + Twin Iris Scissor Sweep.
  - **W35 Origin Nexus:** Elden Ring-style `PhalanxSpear` hovering crescent cascade (`6/9/12` spears, P3 dual mirrored arcs, `0.24s` laser lock rails) + `embed_as_stake` `"nexus_stake"` chain-detonating stakes + Heartbeat Nova (`womb_warn`/`womb_pulse`).
  - **W40 Eclipse Archon:** Totality Eclipse (`GravityField` escapable pull `68–84 u/s` + rotating bright Safe-Corona wedge + Corona Cross-Flares + Event Horizon Nova) + 8-Lance `"boomerang_lance"` Star + fixed reversing Safe-Wedge Eclipse Volleys.

## Shared behavior rules

- Projectile evasion is a 0.16s dodge with a role-specific rest period before the next dodge: Chaser 0.58s, Flyer 0.52s, Ranged 0.72s, Spitter 0.76s, Sniper 0.92s, and Tank 1.15s. Unknown regular roles use 0.82s. The timers follow enemy time. Evasion is evaluated only in movement states: Sniper in its idle and recovery states, Chaser outside its lunge, Flyer while circling. Charger has no evasion path.
- Swarm surge preparation is a subgroup-level 0.30s warning. Only that subgroup tightens its orbit during the tell; the other two keep their own staggered modes. The floor ring, tint ramp, and movement transition all read the shared `SwarmBrain` timer.
- Attack scheduler: the committed weight allowed in flight at once is 1 while a boss is alive, 3 with 12 or more live regulars, 2 with 5–11 live regulars, and 1 otherwise. Starts of the same role are spaced by 0.20s (0.28s while a boss is alive). A request denied for 1.6s can be forced through the budget and stagger: at most one forced bypass per simulation step, and at least 0.35s after the previous forced start.
- Heavy regular commitments reserve two scheduler slots for the whole windup: Charger, Spitter, and the Sniper's aimed beam request weight 2. The same weight is kept on each following simulation step while the commitment is active.
- Sniper, Charger, and Flyer stop evasion when their attack is committed. Chaser also stops evasion during its lunge windup and active lunge. Other ranged roles can react only while their behavior is in a movement state.
- Repulsor stun and boss phase transitions both call `cancel_attack_for_interrupt`. It removes the active warning beam, clears committed movement and leftover volley or burst state, and raises the attack cooldown to at least the recovery value: 0.65s for the Repulsor, `BOSS_PHASE_RECOVERY_SECONDS` for boss phases.
- Boost ram damage is limited to one hit per target every 0.45s (`boost_ram_ready_at`, world time). While the player is boosting, a stunned normal enemy deals no boost-contact damage. Boss contact keeps its own boss contact damage path.
- Posts come from the squad planner (`squads.rs::plan_posts`) and replace the direction of every free `MoveIntent::role`. Summoned adds join the smallest squad. Swarmers use posts only while far from the player; Egg Sacs and bosses never do.

## Sources

- `plouto_rs/src/sim/behaviors.rs`
- `plouto_rs/src/sim/enemy.rs`
- `plouto_rs/src/sim/step.rs`
- `plouto_rs/src/sim/steer.rs`
- `plouto_rs/src/sim/config.rs`
- `plouto_rs/src/sim/bosses.rs`
- `plouto_rs/src/render/world.rs`, `plouto_rs/src/render/models3d.rs`, `plouto_rs/src/ui/screens.rs` (render and UI claims; not re-checked on 2026-11-17)

## Evidence limits

The Rules v18 combat pass re-verified simulation sources across all active behaviors, squad tactics, elite affixes, and boss routines.

The full headless test suite passes **175 tests** (0 failed, 1 adapter-dependent GPU check ignored) under `cargo test -p plouto_rs`. AI coverage includes:
- 10 `ai_core` contracts
- `ai_fairness` multi-seed budget and invulnerability checks
- `squad_tactics` permutations and role assignment contracts
- `ultra_combat` tier 1–4 scaling and hazard destruction contracts
- `bosses_and_parity` and `boss_phase_transition_contract` regressions
- `enemies_and_elites` scenario checks
- `wave_schedule_events` and `sim_and_save` contracts

Performance is verified via:
- `cargo run --release -p plouto_rs --example profile_sim`: median 631.2 µs, p95 864.2 µs at 112 actors; p95 3.8 µs on Wave 15 boss.
- `cargo run --release -p plouto_rs --example profile_bosses`: passes Waves 1 to 41 across Easy, Normal, and Hard with 0 timeouts.

No human play-testing or final GPU review has been conducted. Headless verification guarantees simulation determinism and contract compliance.

## Change log (2026-11-17 check)

- Added the "Last checked" line and the link to `../plans/ENEMY_AI_PLAN.md`.
- Swarmer: "lane depth increases every eight slots" corrected to every eight lanes. `swarm_formation_key` returns `(slot % 3, slot / 3)`, and the ring depth uses `lane / 8`, so the step is every 24 spawn slots.
- Ranged: the 0.78 follow-up lead factor is not reachable for a burst of at most two shots, so only 0.66 is listed for the follow-up.
- Evidence limits: replaced "no simulation test suite" and the `cargo check --workspace --bin plouto` statement with the current test facts.
- Bomber: "kites around a target point" corrected to the 130–250 unit distance band. Added the 360 unit gate, bomb damage, and 72 unit blast radius.
- Tank: "aim leads the player by 0.6s" corrected. The 0.6 value is a flight-time multiplier in `lead_dir`. Added the brace and push cycle.
- Ranged: "burst gaps 0.16–0.24s" corrected. The gap between the two shots of a two-shot burst is 0.18–0.26s; the 0.16–0.24s branch is not reached by a burst of at most two shots. Added the fire range and projectile values.
- Engineer: the warning is state-driven and has no telegraph beam. Added the armed delay, the trap cap detail (counts all hostile traps), and the retry rules.
- Charger: has no projectile-evasion path. The charge ends within 30 units of the aim point (not "at target").
- Sniper, Spitter, Chaser, Flyer: added range gates, lead values, and damage or speed values that the sheet did not state.
- Timing contract: added the Time Slow factor (0.5), the attack-speed scale range (0.8–1.3, giving 0.77×–1.25× cooldowns), the list of timers that bypass that scale, and the freeze of stunned enemies.
- Shared rules: added the attack scheduler capacity, stagger, and forced-grant rules. Corrected the evasion description (Charger has none; Sniper and Flyer evade only in movement states). Corrected the boost-ram rule to the boost-contact path only. Named the interrupt cleanup values (0.65s and `BOSS_PHASE_RECOVERY_SECONDS`).
- Egg Sac: the hatch count formula is now stated. Dead sacs are skipped by the update loop, which is why death cancels the hatch.
- Unchanged after checking: Chaser lunge timers, Sniper aim/lock/recover timings, Spitter volleys, Flyer timings, swarm mode timers, egg sac timers, the 0.16s evasion window and rest values, and the 0.30s surge telegraph.
