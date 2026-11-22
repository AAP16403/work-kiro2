# RPG Rewards and Mutator Improvement Plan

**Created:** 2026-11-17  
**Scope:** Rust simulation and its player-facing reward text.  
**Status:** Source corrections are implemented for the issues listed below. Both rules-14 release profiles compile the updated simulation and match all 30 deterministic checkpoints. The full archive includes this plan and the final report records package hashes.

## 1. Goal

Make boss rewards, permanent upgrades, pickups, and run mutators do what their cards promise throughout the run. Preserve the existing fast arcade loop and the current reward economy. Remove no-op choices and incorrect descriptions, make active cooldown reductions visible in actual play, and keep all changes deterministic for replay compatibility.

This is a source-level gameplay pass. It does not add an XP/level system, new sectors, obstacles, sound, or new pickup categories. Existing reward values and score multipliers remain unchanged unless the source demonstrates a no-op or an incorrect description.

## 2. Rules and constraints

1. The deterministic simulation owns combat, cooldowns, weapon cadence, reward application, and mutator behavior. Rendering only presents state supplied by the simulation.
2. Any change that can alter a run advances `SIMULATION_RULES_VERSION`. This pass uses rules version 14; recordings with older versions must be made again.
3. Cooldown improvements may shorten a timer already in progress. Expiration of a temporary effect must never lengthen a timer that was already scheduled.
4. Weapon-specific reload floors are authoritative. A player fire-rate reward cannot make Heavy Cannon, Flak, or Siege Mortar ignore their minimum reload interval.
5. Do not change reward strength or mutator score multipliers based on a single sample. First collect comparable, repeatable evidence.
6. Do not open the game window or run live play unless the user asks. Sound work remains excluded.

## 3. Systems traced during the audit

| System | Source path | Flow |
| --- | --- | --- |
| Pickups | `plouto_rs/src/sim/powerup.rs`, `sim/step.rs` | Pickup magnet and collision apply a typed effect, then emit a popup and collection event. |
| Boss temporary rewards | `plouto_rs/src/sim/rpg.rs`, `sim/step.rs` | Validate a reward key and duration, update active effects, recompute `TempMods`, and apply the reward. |
| Boss permanent rewards | `plouto_rs/src/sim/rpg.rs`, `sim/step.rs` | Update the player or run relic state; an invalid/no-op choice keeps the reward selection open. |
| Fire cadence | `plouto_rs/src/sim/weapons.rs`, `sim/step.rs` | Weapon interval is scaled by player cadence, clamped by weapon reload floors, and optionally jittered once per shot. |
| Dash and Ultra cooldowns | `plouto_rs/src/sim/player.rs`, `sim/step.rs` | Absolute deadline plus duration feed simulation readiness and the HUD indicator. |
| Mutator state | `plouto_rs/src/sim/mutators.rs`, `sim/level.rs`, `sim/step.rs` | Normalize the selected set, alter authored wave setup, then shape eligible enemy volleys deterministically. |
| Wave-clear weapon upgrade | `plouto_rs/src/sim/step.rs`, `sim/powerup.rs` | Roll against a weapon rank and equip a permanent base weapon, preserving any active temporary pod. |

The interactive source audit `docs/design/POWERUPS_RPG_MUTATORS.html` remains a rules-13 snapshot. For exact current behavior, follow the Rust source and this rules-14 plan; the snapshot is not a release authority.

## 4. Confirmed issues and implementation decisions

### 4.1 Fire-rate plateau and no-op rewards

The player cadence multiplier bottoms out at `FIRE_RATE_RATIO_MIN = 0.65`. With the base interval `PLAYER_FIRE_RATE = 0.28 s`, the effective floor is `0.182 s`. A reward floor below this point can keep changing a stored stat without improving cadence. It can also allow the same permanent reward to appear after it has stopped changing gameplay.

**Decision:** Define one effective player floor from the base interval and ratio floor. Permanent fire-rate upgrades stop at that value; a capped permanent reward is ineligible. A fire-rate pickup at the cap converts to +1 damage and shows `DAMAGE UP`.

**Weapon rule:** `get_effective_fire_rate` still applies `weapon_min_cooldown`. Explosive reloads therefore remain at least 0.70 s for missiles, 0.85 s for Flak, and 1.30 s for mortars regardless of reward stacks.

### 4.2 Active shot cadence after a reward

A permanent fire-rate reward, Hot Trigger, or a fire-rate pickup changed the multiplier used for future shots, but did not move the already-scheduled next shot. The player could wait out the old longer interval even though the card had just granted faster fire.

**Decision:** When a change improves cadence, recompute the pending deadline from the last shot using the new effective interval. Infer and preserve the jitter scale already rolled for that shot. Clamp to the weapon reload floor and current simulation time, and only replace the deadline when it moves earlier. Skip the fixed-cadence Laser effect.

When a temporary cadence reward expires, keep the scheduled deadline. This preserves the final shot interval already earned and avoids pushing a shot later during expiry.

### 4.3 Active Dash and Ultra cooldown reductions

Quick Dash reduced a run multiplier, and Ultra Flux reduced its cooldown multiplier, but an already-running cooldown retained its original deadline. The resulting reward was numerically active but visually and mechanically delayed until a later use.

**Decision:** On a permanent Dash reduction, shorten the current dash deadline from its recorded start time using the new duration. On Ultra Flux, shorten an active Ultra cooldown from its start time using the new duration. If the timer is already ready, leave it ready. When the temporary Ultra effect expires, do not extend a cooldown that is already in progress.

The HUD continues to use the same deadline and total duration fields, so its progress display follows the shortened cooldown rather than requiring a second timer model.

### 4.4 Permanent weapon upgrade hidden by a temporary pod

At wave clear, the upgrade roll compared the candidate to `current_weapon`. A short-lived weapon pod could therefore make an eligible permanent upgrade look weaker and suppress it. The permanent equip path already preserves the temporary weapon and stores the upgrade as the base weapon.

**Decision:** Compare wave-clear candidates to `weapon_base` when a temporary weapon is active; otherwise compare to the current weapon. Keep temporary pickup ranking based on the currently equipped temporary weapon, because that pickup replaces the short-lived weapon currently in hand.

### 4.5 Bullet Hell spread omitted the wrap-around gap

The extra-shot selector split only gaps between adjacent sorted angles. It ignored the interval from the last angle back around to the first, so the selected gap could be visibly wrong when the widest opening crossed `-π/π`.

**Decision:** Treat angles as a circle. Evaluate every adjacent gap plus the final-to-first wrapped gap, insert the midpoint of the widest gap, and sort the result before the next insertion. Preserve existing projectile ownership and all other volley rules.

### 4.6 Mutator selection and reward descriptions

An invalid mutator toggle returned the current list without normalizing it. Several descriptions also implied a multiplier or UI state that the source did not implement.

**Decision:** Normalize the existing set for an unknown toggle. Describe Bullet Hell as faster enemy bolts plus an extra spread shot on non-bomb volleys; describe Frenzy as applying to non-boss waves up to the wave cap. Clarify that the damage pickup adds flat damage, Boost grants its stated shield fallback, Ultra Flux adds a charge only below its cap, and Dash/Boost upgrades update capacity and refill as implemented.

Also resolve the short `OVERDRIVE` popup collision by labeling the pickup `BOOST OVERDRIVE`. Correct relic guide copy to match the labeled HUD badges. These are copy changes only.

## 5. Balance decisions kept stable

- Do not add experience, levels, skill trees, or a second progression currency. Wave clears and boss rewards remain the RPG progression loop.
- Do not adjust boss HP, reward probabilities, durations, pickup weights, mutator score multipliers, or damage values in this pass.
- Do not add new obstacles or sectors. The arenas remain open.
- Do not add sounds or sound-driven telegraphs.
- Do not change hit radii when changing a visual label or reward description.

These boundaries keep the repair evidence focused on correctness and accurate communication instead of mixing unrelated balance or content changes into the same replay rules update.

## 6. Source acceptance checklist

| Check | Acceptance condition | Status |
| --- | --- | --- |
| Cadence floor | Stored fire-rate upgrades stop at `PLAYER_FIRE_RATE * FIRE_RATE_RATIO_MIN`; explosive reload floors still apply. | Implemented |
| No-op permanent reward | `perm_fire` is not offered at the effective floor; rejected choices do not close the reward screen. | Implemented |
| Pickup fallback | Fire-rate pickup at the plateau grants its documented damage fallback and popup. | Implemented |
| Pending cadence | A newly improved cadence can only move an already pending shot earlier; jitter and minimum reload remain respected. | Implemented |
| Active Dash timer | Quick Dash shortens a partial cooldown and cannot add time to it. | Implemented |
| Active Ultra timer | Ultra Flux shortens an active cooldown; effect expiry never adds cooldown time. | Implemented |
| Temporary pod interaction | Wave-clear permanent weapon upgrade checks the permanent base weapon. | Implemented |
| Circular volley | Largest-gap search includes wrap-around and inserts deterministic midpoints. | Implemented |
| Mutator selection | Unknown toggles return a normalized selection. | Implemented |
| Player-facing text | Pickup, reward, mutator, and relic copy agrees with source effects. | Implemented |
| Rules compatibility | Replay rules version is 14. | Implemented |

## 7. Verification and release evidence

The optimized Rust release build is the compile gate for this pass. The headless simulation profile is run twice and compared by the six state checkpoints in each of five scenarios (30 checkpoints total). Both profile files must declare rules version 14. Performance values are not treated as acceptance evidence when another build is competing for CPU; timing must be repeated on an idle machine before claiming the 1 ms synthetic-crowd target.

The project release packager stages the runnable Windows game, full Rust source archive, Python history, reports, profiles, and the friend ZIP. It validates executable identity, profile version/checkpoints, file hashes, required files, and friend-package exclusions before replacing the prior release. The friend package is the only archive intended for a player; it contains the executable, icon, assets, and short instructions.

No game window, live play session, or test suite run is part of this pass. This is a source and headless-build verification boundary, not evidence that the reward pacing or mobile touch feel has been human-play-tested.

## 8. Follow-up work

This plan closes the issues confirmed in the source audit. If later play feedback reports a balance problem, gather repeated deterministic runs across difficulty, weapon class, and reward combinations before changing values. If the RPG loop is expanded, propose new progression only as a separate design decision with clear pacing, save compatibility, and UI ownership.
