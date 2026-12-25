# Changelog

All notable changes to PLOUTO (Rust crate `plouto_rs`) are recorded here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.6.0] — 2026-12-25 (Simulation rules 31)

The gun used to deal 70 to 80% of all damage, so most other choices hardly mattered. Now every part of a build works together. Saved runs and replays from 0.5 cannot be loaded; a saved run pays out its Stardust.

### Families

- Mutation cards, shop items, relics, ships and picked-up guns share six families: Gunner, Blast, Swift, Hull, Storm and Fortune. They replace the separate card tags and item tags.
- Every point in a family makes its effects 6% stronger. 3, 6 and 9 points pay bonuses.
- **Doctrines:** the first family to reach 10 points changes how the ship fights for the rest of the run. Second Gun, Aftershock, Afterimage, Bastion, Thunderhead or Jackpot.
- Cards and shop offers lean toward the families a run already has.

### Power

- Effects such as lightning, blasts, blades, drones and Ultra now scale with the ship's own gun, so gun upgrades help every build. Late in a run they deal more than half of the damage.
- Fire rate a gun cannot use becomes damage. Fire-rate cards used to do nothing once the limit was reached.
- Evolutions are worth the four cards they cost: Storm Lattice, Bullet Tempest, Solar Halo, Swarm Carrier and Phantom Drive were almost worthless.
- Detonator blasts deal a share of the victim's hull. Twin Barrels bolts deal 36% instead of 85%.
- Two new cards: Riposte turns a Perfect Dodge into an attack, and Spiked Hull answers every hit.
- Bosses resist runaway builds more, and late enemies have more health and hit harder. Weak and strong builds are closer together.

### Fixes

- Phase Missiles, Swarm Carrier missiles and Wingman shots never homed. Now they do.
- Fire left by the Ember ship and afterburn stayed at 4 damage for the whole run.

## [0.5.2] — 2026-12-24 (Simulation rules 30)

- **Touch aim assist:** Boost, Dash and Ultra sit under the same thumb as the aim stick, so the ship now aims and fires by itself while one of them is in use, and for a third of a second after. Green brackets mark its target. Ultra takes the line that catches the most, with bosses first. Touching the aim stick always takes over.

## [0.5.1] — 2026-12-24 (Simulation rules 30)

Comfort, clarity and balance. Saved runs and replays from 0.5.0 cannot be loaded; a saved run pays out its Stardust.

### Controls and settings

- The pause menu has Settings and Restart. Settings returns to the run.
- Every gameplay key can be changed. The HUD, menus and Guide show the new keys.
- Frame limit: VSync (new default), 60, 120, 144, 240 or Unlimited. The game used to draw as fast as it could, which heats laptops.
- View zoom from 80% to 150%. Auto enlarges the view on screens taller than 1080 lines.
- Controller: the right bumper switches tabs and Select toggles auto-fire. Hints follow the device in use.
- Esc on the main menu asks before quitting. A notice appears if a run cannot be saved.

### Clarity

- The ship wears a white marker drawn above every effect. It grows stronger in a crowd.
- The idle reach of support and elite enemies is a thin ring, so only real danger looks dangerous. Nearby shots and danger zones are drawn above explosions.
- Offscreen arrows are larger, flash for attacks that can reach you, and point out the last three enemies.
- The hull bar shows what was just lost. Low hull and a broken shield are unmistakable.
- The shop explains item sets, says how much scrap is missing, and asks twice before a sale. The pause screen lists the whole build with effects and scrolls.
- The Guide covers item sets, ship mastery, saving and events.

### Fixes

- A double click on a boss reward could take the second card unseen.
- Dry Dock's halved repairs now apply to shop and event repairs.
- Hair Trigger, Pulse Nova, Rail Core, Bulwark Frost, Redline and Bounty Board described effects they did not have, or left some out.
- Settings changed during a run are now recorded, so saved runs and replays stay exact.

### Balance

- Enemies hit harder from wave 11 on, up to about a quarter more at wave 40, and ordinary enemies have more health. The second half of a run had gone flat.
- Juggernaut's shockwaves cost less, and every ground shockwave weakens as it spreads.
- The wave 35 boss hits about a fifth harder.
- The last enemies of a wave speed up further if nothing has fallen for 45 seconds.

## [0.5.0] — 2026-12-24 (Simulation rules 29)

Runs now have a route, a shop and an ending. Replays from 0.4.0 cannot be loaded.

### Runs

- **Ending:** beating the wave 40 boss wins the run. Finish there, or enter endless mode, where every five waves is a tougher Depth.
- **Save and continue:** the run is saved after every wave, on Save & Quit and when the game closes. Continue opens it paused. Saves from other simulation rules pay out their Stardust instead.
- **Sectors:** after each boss, choose the next of three sectors. Each of the 16 types has an arena shape, a rule and a reward. Short events with a choice can appear between waves.
- **Shop:** enemies pay scrap. The shop opens after every boss and after waves 3, 8, 13 and so on, with six offers, rerolls, locks and selling. Prices follow the wave.
- **Items:** 53 items in four tiers. Many trade one stat for another, some are cursed, and sets of a tag give bonuses.

### Ships and progression

- Pods and skins are one choice: 6 ships with 4 variants each. Every variant changes play and has its own look. Each ship has its own hull model.
- Each ship has mastery levels 1 to 10 that unlock variants and small perks.
- The Hangar has 14 upgrades in three branches, with a free respec. Hull, damage, shield, speed and crit ranks are smaller than before; owned ranks are kept and refund at the new prices.
- Unlocked skins unlock the variants that wear them.

### Enemies

- **Sentinel:** carries a wide shield in front that protects its squad. Flank it or break it.
- **Splitter** breaks into pieces that try to rejoin. **Tether Twins** are joined by a burning beam. **Burrower** erupts from under the floor. **Harvester** steals power-ups. **Conductor** drives another enemy from the back. They arrive one at a time between waves 13 and 24.
- Chasers, Flyers, Bombers and Swarmers gain a new trick from wave 20.
- Waves after the tenth have themes, such as Siege, that never repeat twice in a row.
- The last few enemies of a wave speed up if nobody has fallen for 16 seconds, and Menders with only Menders left join the fight. Two Mender Flyers could hide behind each other and heal for ever.

### Balance

- Late bosses have more health to match what the shop, sectors and ships add: the wave 40 boss has about 131,000 on Normal. Ordinary enemies gain a little too.
- After 50 seconds a boss's armour cracks and it takes more and more damage, so a weak build gets a long fight, not an endless one.

## [0.4.0] — 2026-12-23 (Simulation rules 28)

Levelling, power-ups, scaling, bosses and arena reworked after a survey of 36 games and groups of games (`docs/research/GAME_SURVEY.md`). Replays from 0.3.x cannot be loaded.

### Levelling

- Every level gives +4% damage and +3 hull on top of the card. A 40-wave run reaches about level 32 instead of 15.
- Cards have a rarity: Common, Rare and Epic give 1, 2 and 3 levels. Every fifth level is a milestone with Rare cards or better.
- Six repeatable cores (Power, Cadence, Precision, Hull, Thruster, Barrier), ten ranks each. One is in almost every draft.
- Six new mutations (Executioner, Slipstream, Cryo Rounds, Stormcaller, Aegis Weave, Scavenger) and two new evolutions (Absolute Zero, Reaper Protocol).
- Every boss kill raises the mark of the ship's own gun.

### Power-ups

- Damage, fire rate and speed pickups are 12-second surges with three tiers. They used to be permanent, so one lucky run could deal several times the damage of an unlucky one.
- Timed pickups add time, up to twice their duration, instead of restarting.
- Collecting a weapon again raises its mark, up to MK 5, for +12% damage each.
- New pickups: Nova Bomb, Phase Ward, Data Core and Apex Core.
- A pickup always drops within nine kills. Repairs are more likely when the hull is low.

### Scaling

- The pause screen shows the ship's full stats and where its damage comes from. Cards show the current and next value.
- Fire-rate bonuses keep working for longer before they reach their limit.
- Small damage upgrades are no longer lost to rounding.
- Enemy health, late wave sizes and enemy damage rise with the stronger player.

### Bosses

- Two new attacks each for Storm Sovereign, Prisma Overlord, Forge Warden, Brood Matriarch, Origin Nexus and Eclipse Archon, with less idle time between attacks.
- Health follows the player's power: 1,756 at wave 5 and 50,730 at wave 40 on Normal (was 1,378 and 18,386).
- Boss armour: one hit takes at most 5% of a boss's health, and very fast damage is softened. Ultra ignores it.
- Each new boss phase drops a pickup.
- Fixed: Eclipse Archon almost never used its signature attack, and one Forge Warden barricade never appeared.

### Enemy movement and squads

- Enemies travel on smooth curves to a post around the player instead of straight at them. In the movement test, 12–35% of travel is now straight at the player; it was 74–96%.
- Every enemy has a duty: Vanguard, Striker, Skirmisher, Gunner, Marksman, Controller or Horde. It sets where the enemy stands and what it does.
- Waves split into one to four mixed squads that enter from different sides, hold different sides, cut off the player's path and leave a gap to escape through.
- Squads take turns to press. Standing still tightens the ring.
- Adding an enemy now takes one card for spawning, squads and positioning. See `docs/design/ADDING_ENEMIES.md`.

### Arena

- The standard arena is about 17% wider. Settings has an Arena Size slider from 75% to 140%.

## [0.3.3] — 2026-12-23 (Simulation rules 27)

- **Fixed the ship vanishing in a crowd:** below about 32 FPS, a few quick hits made the ship's recoil animation grow without limit and throw its picture off screen. The recoil is now stable at any frame rate.

## [0.3.2] — 2026-12-23 (Simulation rules 27)

Every combat effect redrawn. Combat rules are unchanged.

### Effects

- New shaded materials for fire, smoke, scorch marks, lightning, beams, plasma, molten rock, acid, blast waves, rune circles, danger zones, shield bubbles, vortexes, black holes and light pillars replace flat circles, outlines and triangles.
- Explosions, kills, hits, crits, dashes, evolutions, Perfect Dodge and boss deaths are layered: flash, fire, debris, smoke and a burn mark on the floor.
- Each weapon's shots have their own shape, and enemy shots keep a dark rim so they stand out.
- Ground attacks fill up as a warning, then erupt. Mines, spikes and stakes are physical devices.
- Pickups are larger capsules with clear emblems, and weapon pods wear the colour of their shots.
- Enemy and boss engines, cores and charge-ups, the player's shield, engines, boost and damage smoke are redrawn.

### Fixed

- Filled wedges drew a faint disc over the area they should have left empty.
- The solar flare warning was turned 45 degrees away from its beam.

## [0.3.1] — 2026-12-22 (Simulation rules 27)

Changes from the first play session.

### Bosses

- **Ocular Abyss (wave 30):** the cage no longer drags in a player who is outside when it closes, no longer hurts on touch, and a dash through the wall breaks out. It warns longer, lasts 5.5 s instead of 8.8 s, and its signature never starts on a caged player.
- **Gorgon Juggernaut:** rebuilt around the ground. Pound combos with expanding shockwave rings, leap slams, molten fault lines, and rushes that stun it for 1.4 s when it hits a wall. Worldbreaker is now six giant pounds.

- Boss health now rises 1.12x at wave 5 up to 1.4x from wave 25, because Ultra no longer carries fights.

### Enemies

- Each role has its own move: Chaser blinks beside you, Charger leaves a burning road, Flyer strafes with darts, Ranged throws a returning disc, Spitter lobs acid pools, Tank stomps a shockwave, Engineer links mines with a fence, Bomber drops a row of bombs, Sniper takes a quick second shot after a miss.
- Regular enemies no longer start an attack while the player is mid-dash.

### Ultra and upgrades

- Ultra is rare again: about one charge every three waves instead of more than one per wave. Bosses, elites and objectives charge it; ordinary kills barely do and crits no longer do. The Ultra button shows progress to the next charge.
- One Ultra takes 20% of a boss's health instead of 30%. Three charges take 55%, four take 75%.
- Ordnance Lab levels that rounded away to nothing now add a full point of damage (3 levels instead of 5).
- **Crash fixed:** the game could close when chain lightning killed a boss while one of your shots was landing.
- Stronger speed, hull, fire rate, shield and dash rewards and four relics; slightly weaker crit reward.

## [0.3.0] — 2026-12-22 (Simulation rules 26)

Replays recorded under rules 25 must be recorded again.

### Combat

- **Perfect Dodge:** dashing through a live attack refunds the dash, charges the Ultra, scores 150 and slows enemies for 0.85 s (Focus).
- **Boss break gauge:** sustained damage breaks a boss. It stops attacking for 2.6 s and takes 35% more damage. Each gauge is larger than the last.
- **Boss signature attacks:** all 8 bosses open phases II and III with a named set piece (for example Tempest Lattice, Worldbreaker, Eclipse Requiem) that always leaves a way through.
- Boss health now rises with player builds (1.27x at wave 5 up to 1.75x from wave 25).

### Progression

- **Evolutions:** a mutation at level 3 plus its partner unlocks one of 6 evolutions, always offered first.
- **Rerolls:** at least one draft reroll per run (R, Y on a gamepad, or the button).
- **Stardust and Hangar upgrades:** runs earn Stardust for 8 permanent upgrades. Daily Challenge ignores them.
- **Run report:** letter grade, stats, build and Stardust after each run.

### Presentation

- New per-pixel sky (nebula, stars, ringed planet) and plated arena floor for all four shapes, with a palette per sector.
- Relit models, clearer enemy silhouettes, a redesigned player ship, and bosses that keep their armour colours when enraged.
- New attack warnings, projectiles, explosions, boss entrances and deaths, damage numbers, screen shockwaves, and filmic colour.
- Redesigned HUD, main menu, pause screen, mutation cards and Hangar.

### Audio

- Fixed combat music never playing: the game asked for a track name the loader did not know.
- New menu, combat, boss and game-over music, 6 new effects and 16 rebuilt ones, generated by `tools/synth_audio.py`. Menu clicks are audible again.

### Fixes and performance

- Text is centred on capital height. It sat about a fifth of its size too high on every button and panel.
- Two-line comms messages no longer print in reverse order.
- Enemy models are built on several threads; the 65-actor render benchmark takes less than half its previous CPU time.
- `profile_bosses` picks mutation cards; it had stalled at the first draft.
- Added `capture_frames`, which renders gameplay and menus to PNG without a window.

## [0.2.7] — 2026-12-22 (Simulation rules 25)

- Render-only enemy distinguishability and locomotion polish pass (no simulation changes; `SIMULATION_RULES_VERSION` stays `25`, full replay compatibility with `0.2.5`/`0.2.6`).
- Gave all 11 regular enemies distinct 3D hull armor liveries and aligned signature colors (`chaser` crimson-charcoal, `bomber` hazard bronze/ochre, `ranged` cobalt navy, `sniper` royal indigo, `tank` olive-steel, `charger` rust-iron, `spitter` moss-olive, `flyer` silver-ice, `engineer` teal-mint with mint-emerald reactor, `swarm` plum-magenta, `egg_sac` bio-plum chitin).
- Wired elite 3D armor trim (royal gold `ShellLight`, affix-tinted `Accent` for `swift`, `warden`, `mender`, `shielded`, `splitter`, etc., plus an additive crown halo) and colorblind 3D tinting for both regular enemies and bosses (`draw_enemy_model_posed` and `draw_boss_model_posed`).
- Added continuous Bomber yaw spin (`reduce_motion`-safe), an orbiting mint-emerald Engineer diagnostic beacon node, out-of-phase Spitter cruising bubble pumping, continuous Tank moving tread thrum, stronger Charger stalking jaw breathing and turbine pulse, amplified Chaser/Flyer wing motion, and faster Swarm wing buzz.
- Replaced the shared hover bob with per-role locomotion cadence, cruising pitch/roll personalities, role-coded ground footprint markers, and an expanding spawn-in warp ring.
- Updated `docs/design/ANIMATION_STATE_MAP.md` and added 2 regression tests in `plouto_rs/tests/render_and_ui.rs`.

## [0.2.6] — 2026-12-22 (Simulation rules 25)

- Render-only polish pass (no simulation changes; `SIMULATION_RULES_VERSION` stays `25`, full replay compatibility with `0.2.5`).
- Upgraded shared 3D enemy/boss pose pipeline with `draw_enemy_model_posed`, warm-white hit flash blending across all 8 palette slots, windup energy boosts, stun cyan tint/jitter, acceleration banking, dodge-lean rolls, dive/recoil pitch cues, and consistent crimson-hot rage escalation across all 8 bosses.
- Articulated and polished all 11 regular enemy 3D models (Bomber clamp fins and rising payload, Tank reactive surge plates and staggered burst recoil, Engineer splayed Arc-Bolt claw pose and beacon halo, Spitter nozzle splay, Ranged/Sniper thrusters and lock stabilizer fins, Charger skid-brake horn splay, Chaser/Flyer swept lunge and dash fins, Swarm thruster and surge tuck, Egg Sac imminent-hatch spines).
- Choreographed all 8 boss 3D models with sub-state poses and model-anchored VFX (Storm Sovereign crystal collapse/flare/spiral and inter-crystal arcs, Prisma Overlord refract deploy and eye flare, Forge Warden rotating toothed cogwheel and overhead slag heave, Brood Matriarch swoop/artillery/rally poses, Gorgon Juggernaut seismic/boulder windups and exhaust flames, Ocular Abyss scissor jaws and pupil narrowing, Origin Nexus phalanx halo and stakes flare, Eclipse Archon totality corona rings and lance draw-back).
- Upgraded arena ability, hazard, elite, trail, and projectile visuals (molten pool hot-spots, chain-linked nexus stakes, forged caltrops, dashed squad tactic links, pylon-crowned ArenaCage, swirling GravityField, shadowed comet meteors, counter-rotating RefractionNode prisms, faceted PhalanxSpear lock reticles, Tank surge arc, Charger skid sparks, Swift slipstream wake, Warden hex-arc/bulwark pulse, Storm tripwire Tesla pylons, plus dedicated `tank` siege shell and crackling `engineer` Arc-Bolt projectiles).
- Updated `docs/design/ANIMATION_STATE_MAP.md` to Rules v25 and added regression tests in `plouto_rs/tests/render_and_ui.rs`.

## [0.2.5] — 2026-12-20 (Simulation rules 25)

- Fixed the Android `UnsatisfiedLinkError: cannot locate symbol "__cxa_pure_virtual"` launch crash by linking `libc++_static` and `libc++abi` via `plouto_rs/build.rs` (left unlinked by `oboe-sys 0.6.1`).
- Removed the duplicate `ndk_context::initialize_android_context(...)` call added in `0.2.4` (verified on Android 14 hardware that `android-activity` / `winit` already initializes `ndk-context`, so calling it twice triggered `assertion failed: previous.is_none()`).
- Removed the now-unnecessary `libc++_shared.so` copy from `android/app/build.gradle` (shrinking the APK to ~50 MB).

## [0.2.4] — 2026-12-20 (Simulation rules 25)

- Fixed an immediate Android startup crash ("PLOUTO keeps stopping") in `0.2.3`: initialized `ndk-context` from `AndroidApp` before opening `rodio`/`oboe` audio (`android-activity 0.6` does not populate it automatically).
- Added a panic guard around `OutputStream::try_default()` so unusual Android audio drivers degrade to silent playback instead of aborting launch.

## [0.2.3] — 2026-12-20 (Simulation rules 25)

### Replayability Overhaul

- **XP Leveling & Build-Defining Mutation Drafts:** Level up quickly from kills and objectives (first draft in Wave 1) to pick from 12 stackable mutations (max Lv. 3) across 4 synergy tags (`Ballistic`, `Volt`, `Kinetic`, `Drone`) with 2-piece synergy bonuses, reused card picker UI, and HUD XP/synergy readout.
- **Combo Overdrive Fever:** Combo tiers grant real combat power — `OVERDRIVE` (`3.0x+`), `SURGE` (`5.0x+`), and `FEVER` (`8.0x`) boost fire rate, Ultra capacitor charge, crit chance, pierce, and move speed with pulsing ship auras.
- **Interactive Objectives & Arena-Shape Mechanics:** Mid-wave Overcharge Capture Rings and fleeing Golden Loot Drones start on Wave 2; each arena shape (`circle`, `donut`, `cross`, `diamond`) now has its own signature mechanic including Diamond mirror-wall ricochet damage boosts.
- **Hangar Ship Archetypes & Expanded Mutators:** Added 5 starter ship archetypes (*Vanguard*, *Interceptor*, *Rail-Lancer*, *Bulwark*, *Tactician*) in a new Hangar `Ships` tab, expanded mutators from 5 to 10 (*Ricochet*, *Elites x2*, *Blood Hull*, *Overclock*, *Apex Hunt*) with 2×5 chip grids, and wired full replay determinism for archetypes and mutation picks.

### Android UX, Scaling & Audio

- Normalized cross-device world scaling on Android phones and tablets so gameplay stays consistently sized independent of OS density bucketing.
- Added dedicated phone-friendly compact Menu and tabbed Settings layouts, tightened touch hit slop, left-handed mirrored layout preset, control opacity slider, subtle Android haptics, real display-cutout/gesture safe insets (`shortEdges`), and re-enabled full WAV audio playback on Android via `rodio`/`oboe` with lifecycle pause/resume.

## [0.2.2] — 2026-12-20 (Simulation rules 24)

- Overhauled Android touch controls with a tighter 6% default deadzone, smooth response curve, dynamic origin leashing for fast direction reversals, lower manual aim-to-fire threshold with hysteresis, and jitter filtering.
- Scaled touch sticks, action buttons, safe insets, and the compact combat HUD for small landscape phones (`568×320`–`640×360 dp`) through tablets, eliminating overlaps and bezel dead strips.
- Added persisted Android touch settings for stick mode (Dynamic / Fixed), deadzone (2%–24%), and control size (80%–120%), plus upgraded stick and ability visual feedback.

## [Unreleased] — Simulation rules 24

- Windows and Android show the shared game and rules versions in Settings. The Android package takes its version from Cargo and refreshes cached assets when their contents change.
- Touch movement and aiming use the same directional mapping as desktop controls. Changing the viewport clears old touch anchors.
- Redesigned boss salvage with a named victory header, two reward stages, and layouts for landscape and portrait play.
- Added ten temporary boons and ten unique relics. The run draft includes one available relic and two choices in different upgrade categories.
- Long Fuse extends new weapon pickups by 25% while active. The weapon still expires on its own timer.

## [Unreleased] — Simulation rules 23

- Reduced the Basic Gun's starting uncritical shot damage from 15 to 14. The fire rate is unchanged.
- Wave milestone guns drop as timed pickups. Picking up the same gun resets its timer, and taking another gun starts that gun's timer. The Basic Gun returns on expiry.

## [Unreleased] — Simulation rules 22

- Keyboard, gamepad and touch movement now follow screen directions. Analog input preserves steering strength. F toggles auto-fire during play.
- Dash accepts inputs up to 100 ms before recharge. A brief combat freeze preserves dash and Ultra presses.
- Lethal damage takes priority over pickups, repair relics and wave rewards. Surviving a wave clears stray attacks and shows the next wave countdown.
- The main menu shows the selected pod and complete enemy tips. Settings captions have room above their controls. Run summaries report the last hit, dodge advice, unlocked skins and any save failure.
- Daily runs, changed graphics settings, window resizes, auto-fire toggles and partial reward choices now verify in recordings. Recording leaves scores and progression alone. Older rules require a new recording.
- Saving preserves graphics options and clears obsolete display presets. The menu reads scores on entry. Background windows stop requesting full-rate rendering.
- Android uses the NDK selected by Gradle when building the Rust library.

## [Unreleased] — 2026-11-21 (Simulation Rules Version 18)

### Enemy AI, Squad Tactics & Boss Overhaul

- **12 Hand-crafted squad tactics** (`sim/tactics.rs`): `PhalanxScreen` (Tank+Sniper), `FlushAndExecute` (Bomber/Charger+Sniper), `KillboxCrossfire` (Ranged+Spitter), `AnvilAndHammer` (Tank+Charger/Chaser), `MinefieldFunnel` (Engineer+Bomber), `MobileBastion` (Tank+Engineer), `ZoneDenialGrid` (Engineer+Sniper/Spitter), `BreachAndFlood` (Tank+Swarm), `ScissorsDive` (Flyer+Charger), `PinAndPelt` (Swarm+Ranged/Sniper), `HighLowPinch` (Flyer+Spitter/Sniper), and `FlushAndFire` (Chaser+Ranged). Squads dynamically evaluate member composition, line-of-sight, and health states to assign tactical roles, adjust formation geometry, prioritize director grants, and render subtle tactical link indicators.
- **Active elite behaviors across all affixes**:
  - `mender`: Backline Escort routes behind injured allies inside a 75–110u support band; excluded from suicide melee roles.
  - `swift`: Slipstream Step triggers every 3.2s on aim/dodge with a 0.18s 2.1× lateral burst.
  - `shielded`: Aegis Recharge channels a 0.80s cyan ring to restore 35% shield when undamaged for 3.5s.
  - `warden`: Bulwark Pulse protects high-threat allies with directional warding.
  - `volatile`: Desperation Surge triggers below 40% HP with +15% speed and a 130u pulsing blast warning ring.
  - `splitter`: Mitosis Fracture ring delays splitling materialization by 0.35s to prevent frame-0 contact damage.
  - `reflector`: Capped bounce reflection with a 0.16s line tell and visible recharge arc.
- **Hold/Tap Charge-Tiered Ultra Overdrive** (`sim/player.rs`, `ui/hud.rs`, `render/world.rs`):
  - Tapping Q / RMB / Y / Touch triggers an immediate **Tier 1 Focused Ultra Laser** (~30% boss max HP impact and screen-wide projectile clear; 0.35s micro-cooldown).
  - Holding charges through **Tier 2 Empowered Wave**, **Tier 3 Glintstone Crescent Wave** (3 charges, sweeping arc cleaving projectiles, traps, cages, and crystals + >= 38% boss HP), and **Tier 4 Arena Cataclysm** (4 charges, wipes all arena hazards and non-boss enemies + >= 67% boss HP).
  - Ultra damage penetrates Tank Armored Surge and Warden shield reductions.
- **Monotonic Boss HP Scaling**:
  - Replaced legacy doubled Wave-5 and Wave-10 boss health with a smooth, strictly monotonic quadratic curve across all difficulties: `base_curve(w) = 720 + 78*w + 4.8*min(w,45)^2 + 460*max(w-45,0)` multiplied by boss factor and difficulty scaling (0.85 Easy, 1.00 Normal, 1.18 Hard), scaling from 1,230 (W5) to 13,133 (W40) on Normal.
- **Boss Escorts & Attack Director Gating**:
  - Dedicated opening escorts spawn alongside bosses from Wave 5 to Wave 40 with staggered attack cooldowns.
  - The Attack Director defers regular enemy attack proposals during boss windups and active attacks, preventing unfair multi-threat stacks.
- **All 8 Bosses Redesigned**:
  - Storm Sovereign: Multi-Blink Electric Tripwires, Converging Thunder Cross-Cage, and Spiral Storm Surge.
  - Prisma Overlord: Anchor routing, Opposed Front/Rear Scissor Sweep, and destructible RefractionNode crystals.
  - Forge Warden: Horseshoe Spike Funnel, Molten Slag Bombs with residual pools, and Engineer call-ins.
  - Brood Matriarch: Parabolic artillery egg pods, Queen's Rally triggering Swarm surges, and Predator Wing-Swoops.
  - Gorgon Juggernaut: Anti-kite Seismic Stomp (115u quake + 3 linear fissures), chained Bull-Rushes, and Slag Boulder heaves.
  - Ocular Abyss: Movement-only Arena Cage (275/245/220u, shatters on Tier 3/4 Ultra), Void Meteor Rain, and Tendril Whip Salvos.
  - Origin Nexus: Phalanx Spear cascade (6/9/12 spears with laser lock rails), chain-detonating stakes, and Heartbeat Nova.
  - Eclipse Archon: Totality Eclipse Gravity Field (escapable 68–84 u/s pull + bright Safe-Corona wedge + Corona Cross-Flares), Boomerang Lance Star, and reversing Safe-Wedge volleys.
- **Verification & Benchmarks**:
  - Full headless test suite passes 175 tests across 15 test files (0 failed, 1 ignored GPU check).
  - `profile_bosses` verifies full bot runs from Wave 1 to 41 across Easy, Normal, and Hard with monotonic progression and 0 timeouts.
  - `profile_sim` microbenchmark measures p95 = 864.2 µs at 112 actors and 3.8 µs on Wave 15 boss, safely within the 16.67 ms 60 Hz frame budget.
  - `SIMULATION_RULES_VERSION` bumped to 18.

## [0.1.1] — 2026-11-18 (Simulation Rules Version 17)

### Boss crash investigation

- Fixed an integer overflow when rendering chain lightning. The regression test reproduced a debug-build panic while Prisma Overlord was attacking.
- Prisma Overlord now removes its sustained laser beams when a sweep finishes, preventing residual beam damage during its wing warning or recovery. Covered at normal speed and under Time Slow.
- Added an explicit GPU integration check covering all eight bosses, their three phases, and three personalities, including real beam rendering, bloom, and text submission.
- Rust panics and fatal startup errors now save a timestamped crash report and backtrace to the player data folder. The originally reported packaged-build crash has not been reproduced.
- At the time of this crash-fix pass, simulation rules advanced to version 11.

### Added

- Added a PLOUTO app icon based on the existing player pod and key art. The desktop window uses a multi-resolution ICO; Android uses adaptive and density-specific launcher icons.
- Gamepad support through gilrs 0.11, in `plouto_rs/src/input/` (`gamepad.rs`, `mapping.rs`, `rumble.rs`, `glyphs.rs`).
- Gameplay bindings: left stick moves, right stick aims (keeps the last aim when released), fire on RT, RB, or right stick pushed past 0.5, A dashes, LT/LB boost, Y uses Ultra, Start pauses.
- Menu bindings: D-pad or left stick navigates (repeats after 0.35s, then every 0.12s), A confirms, B goes back. B and Start do nothing on the main menu so a stray press cannot quit the game.
- Gamepad settings: Gamepad on/off, Vibration on/off, Stick Deadzone (0.05–0.5, default 0.18).
- Controller rumble on player damage, death, boss phase change and defeat, and large blasts. Rumble is rate-limited and only runs while the gamepad is the active device.
- Automatic switching between mouse/keyboard and gamepad based on the last input used.
- 15 new achievements, bringing the total to 35: dash_master, overdrive, overkill, scavenger, shield_wall, triple_threat, every_boss, world_tour, daily_driver, mutant, purist, endurance, five_thousand, old_hand, clean_sweep.
- Mid-run unlock toasts for achievements that only go up. Purist waits until the run settles.
- Game-over screen shows new unlocks and up to 2 "almost there" progress lines.
- Hangar achievements tab shows categories, completion percentage, progress bars, and secret entries shown as "???".
- Main menu now rotates through an animated spotlight for all 11 regular enemy hulls; the guide uses accurate role descriptions, semantic symbols, and fitted 3D previews.
- Android debug APK builds successfully for arm64 phones and x86_64 emulators, reusing the Rust game and simulation with multitouch controls, a compact live-state HUD, private saves/assets, NativeActivity lifecycle handling, and no audio. UI and combat rendering now scale with Android density; the latest APK built but could not be reinstalled because no device is currently connected to ADB. Gameplay verification remains open; see `docs/reports/ANDROID_PORT_REPORT.md`.
- Headless contracts for repeat power-ups, temporary weapon restoration, Ultra/Repulsor caps, wave/event rules, and all-eight boss phase transitions.
- Daily records now save their date-associated seed, normalized modifier set, and rules version. A new rules/setup comparison preserves the prior record as history and the menu labels it as such.
- Boss reward offers now favor distinct categories, omit permanent upgrades that cannot change the build, keep repeatable upgrade stacks visible, and show duration/stack context on reward cards.

### Changed

- Boss waves now include authored escorts, and Ocular Abyss, Origin Nexus, and Eclipse Archon choose late-phase patterns based on the player's movement.
- Squads use tank screens, pincers, or ranged crossfire based on the surviving roles. Swarms commit one subgroup at a time to telegraphed surge lanes.
- Added weapon unlock milestones, close-range shot coverage, shared same-step damage arbitration, and more clearance in enemy formations. Simulation rules are now version 17. Replays from earlier rules versions need to be recorded again.
- Doubled wave-5 and wave-10 boss health. Ultra now uses 90 base damage plus an 8× effective-damage term, a 220-unit pulse, and an additional three-lane fan; focused coverage includes all three Ultra variants.
- Increased player, ordinary-enemy, and most boss render scales while keeping simulation hit radii independent. Brood Matriarch's wings are 20% wider. The player dash ghost now uses relative scale factors so its global art scale is applied once.
- RPG and mutator pass: permanent and pickup fire-rate rewards stop at the weapon cadence floor; Bullet Hell inserts its added shot into the largest circular volley gap; invalid mutator toggles preserve a normalized selection. Reward and pickup labels now state their real effect more clearly.
- Active fire, Dash, and Ultra cooldowns now shorten when a reward improves them without extending timers on effect expiry. Wave-clear permanent weapon upgrades compare against the permanent weapon base while a temporary pod is active.
- Added `docs/plans/RPG_MUTATOR_IMPROVEMENT_PLAN.md` with the source paths, confirmed defects, correction rules, balance boundaries, and release evidence for the RPG and mutator pass.
- Documentation reorganized under `docs/`: reports in `docs/reports/`, plans in `docs/plans/`, design references in `docs/design/`, with an index at `docs/README.md`.

### Fixed

- Android now sleeps when the game is unfocused or suspended and caps scheduled redraws at 60 per second while focused. This addresses the repeated background CPU kills seen in the tablet's Android exit history.

- The stale `now` field that broke an earlier test build is fixed. The latest full test run before the daily metadata follow-up passed 159 tests; one adapter-dependent GPU integration test is ignored. The follow-up changes compile with `cargo check -p plouto_rs`; no game window was opened.
- Achievement shield-blocked hits are handled under the new shield rule.
- Enemy contact self-destruct no longer counts as a player kill.
- A wave clear that happens on the same step as the player's death no longer counts.
- Runs ended from the pause menu or by closing the window now settle and count toward achievements.
- `--replay` playback never grants achievements.
- `--record` runs skip progress writes.

### Known issues

- Gamepad support has not been tested on real hardware. Human play-testing of the new work has not been done; the game was not launched during this pass.
- Pads that expose the triggers only as a single axis have no analog trigger. Use RB and LB on those pads.
- Open policy question: abandoned or quit runs inflate achievements based on `runs_played`.
- Open policy question: daily retries count as runs.
- The core typed-role AI, perception, attack director, formation v2, and unified locomotion are implemented. Per-role acceptance, boss prediction migration, persistent telemetry, and stronger moving-player fairness samples remain open in `docs/plans/ENEMY_AI_PLAN.md`.
- Moving-orbit projectile-hit samples remain too sparse for a stable Easy/Hard accuracy conclusion; stationary-target rates are diagnostics only.
- Final GPU appearance, live combat animation, human-play balance, real gamepad hardware, and Android touch/device validation remain unverified.

## [0.1.0] — 2026-11-16

First Rust release. Source of detail: `docs/reports/GAME_IMPROVEMENT_REPORT.md`.

### Added

- Rust is the primary game. The Python project was moved to `archive/python` (224 files) and is no longer the default launch path.
- `run_game.bat` launches the packaged Rust executable first, with a source-build fallback.
- Aegis Relay run relic: Ultra strikes restore up to 14 shield.
- Animated in-game "Flight Link" comms for wave changes, boss arrivals and phases, critical hull, power-ups, and arena events.
- Shaded 3D models for the player pod, all 11 regular enemy types, and all eight bosses, built from the artwork in `assets/artwork/characters/`.
- Eight-screen-heading model review sheets and a deterministic spawn-clearance check across waves 1–20, all four arena shapes, and eight seeds per wave.
- Friend-ready Windows package (`release/Plouto_for_friend.zip`) and a review archive (`release/Plouto.zip`) with manifests and SHA-256 hashes.

### Changed

- Rust arenas are open: interior obstacles are disabled by default and new runs start with an empty obstacle list.
- Regular enemies gained committed windups with visible telegraphs (ranged fire, spitter spread, engineer mines, bomber blasts, tank cannon, Storm Sovereign ring, boss attacks).
- Explosive weapons (Heavy Cannon, Flak, Siege Mortar) have minimum reload windows and radial splash damage.
- Replay format version 4 stores a rules version and periodic state fingerprints, and reports the first failed checkpoint.
- Pickup durations and rarity follow the archived Python classification. Equal or lower rank weapon pods convert to shield or hull instead of replacing the current weapon.

### Fixed

- Wave enemies spawn at the arena rim with separation checks. Regular waves and bosses favor spawn points away from the player.
- Forge Warden spike traps are placed inside the walkable arena.
- When one hit crosses both the 35% rage and 33% phase-three thresholds, the combined boss banner reports both instead of hiding the phase-three cue.
- Enemy and boss clocks respect Time Slow. Interrupted attacks are cancelled cleanly on stun and phase change.
- Projectile hit order is deterministic, and piercing shots resolve every target crossed in one step.
- Ultra label, Ultra gauge, and comms cursor glyph render correctly in the packaged build.
