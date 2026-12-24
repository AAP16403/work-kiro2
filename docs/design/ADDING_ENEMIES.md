# Adding an enemy

Every enemy has one duty. The duty decides where it stands, what it does on its squad's turn, and which squads it ends up in. You write the attack; spawning and positioning follow from its card.

## 1. Pick a duty

| Duty | Job | Where it stands | On its squad's turn | Today |
|---|---|---|---|---|
| Vanguard | Shields the squad, walks the line forward | In front, 165–205 | Advances | Tank, Sentinel |
| Striker | Threatens the flanks | 44–48° to each side with a tank or in a pincer, 185–265 | Dives in, at most half the strikers at once | Chaser, Charger |
| Skirmisher | Never lets the player settle | Sweeps about 55° each way, 165–245 | Keeps sweeping | Flyer |
| Gunner | Crossfire from middle distance | Behind a tank, or 40° or more to each side | Shifts to a new angle | Ranged, Spitter |
| Marksman | One heavy shot from far away | Behind everyone, 330–410 | Shifts to a new angle | Sniper |
| Controller | Takes ground away | Wide, toward the way out | Swings wider | Engineer, Bomber |
| Horde | Numbers | Moves as a pack with its own controller | Surges | Swarmer |

If two duties fit, choose by what the player must do about it. Something they must turn to face is a Striker. Something they must leave cover of is a Gunner.

## 2. Add the card

One line in `ENEMY_CARDS` in `plouto_rs/src/sim/squads.rs`:

```rust
card("lancer", EnemyRole::Lancer, Duty::Striker, ("frontline", 0.6), 3, [200.0, 260.0], 150.0),
//    key       role               duty           spawn class, share   threat  distance band   press distance
```

- **Spawn class** sets the unlock wave and how often the group appears (`ENEMY_CLASSES` in `level.rs`). Use an existing class to mix the enemy into it. Add a class to introduce it on its own wave.
- **Threat** is its difficulty value: 1 for fodder, 4 for a Tank or Sniper.
- **Band** must be inside its attack range, or it will stand there without attacking.
- **Press** is how close it comes on its squad's turn. Use 0 for contact.

## 3. Fill in the rest

The compiler reports the first group. Tests or your eyes catch the second.

1. **Rules the compiler reports:** `EnemyRole` in `enemy.rs` (`from_key`, `key`, `index`), its substates and `attack_phase`; `Kinematics` in `locomotion.rs`; `update_…` and the commit branch in `behaviors.rs`; `attack_category_for_role`, `active_attack_weight` and the per-role array sizes in `director.rs` and `tactics.rs`.
2. **Rules nothing reports:** `holding_telegraph` in `steer.rs` and `enemy_holds_body_anchor` in `locomotion.rs` for its windups; health and speed in `level.rs::profile_for`; the authored wave table and `wave_intro_hint` in `level.rs`; size and colours in `config.rs`; XP in `mutations.rs`; points in `score.rs`.
3. **Looks:** its model and the lists in `render/models3d/mod.rs`, effects in `world.rs`, death in `particles.rs`, HUD role icon and name in `ui/hud.rs`, Field Guide entry, tip and list in `ui/screens.rs`.
4. **Test rosters:** `ai_fairness.rs`, `role_moves.rs`, `render_and_ui.rs`, `sim_and_save.rs` and `squads.rs` each list the enemies.

`sim/bulwark.rs`, `render/models3d/enemies/sentinel.rs` and `tests/sentinel.rs` show a complete example.

In the behaviour function:

- Return `MoveIntent::role(...)` whenever the enemy is free to move. The squad post replaces the direction, so do not write chase or strafe code.
- Return `MoveIntent::hold()` while it aims, `committed(...)` for a dash, and `evade(...)` for a dodge.
- Ask the attack director before attacking, and show a warning first.

## 4. Check it

```powershell
cargo test --test squads --test ai_fairness
```

```powershell
cargo run --release --example profile_movement -- 6
```

`squads` fails if a card is missing or inconsistent. `profile_movement` prints how much travel is straight at the player, how many sides are held, and damage per second. Compare before and after.

## How squads work

- `muster` deals a wave into 1 to 4 squads (one per five enemies or so), one duty at a time, so each squad is mixed. Each squad enters from its own side.
- `choose_formation` picks Phalanx, Crossfire, Pincer, Hunt or Net from the duties present.
- The first squad cuts off where the player is heading. The others take sides around them, always with a gap to escape through.
- Squads take turns: hold posts, press for about 3.4 seconds, fall back. One squad presses at a time, or two from wave 10 when there are three or more.
- Standing still for 3 seconds tightens the ring and lets one more squad press.
- `travel_velocity` moves an enemy around the player on a curve. It hurries when far out of position and eases in at its post.
- `tactics.rs` still pairs roles for attack timing, such as a Sniper firing after a Bomber forces a sidestep.
