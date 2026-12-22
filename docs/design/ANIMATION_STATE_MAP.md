# Animation State Map

**Prepared:** 2026-11-16  
**Last checked against code: 2026-12-22 (Rules v25 render polish)**  
**Evidence:** Source inspection + headless verification (`plouto_rs/src/render/world.rs`, `render/models3d/mod.rs`, `render/models3d/enemies/`, `render/models3d/bosses/`, `tests/render_and_ui.rs`). The game window was not launched.

## Timing contract

- Gameplay poses consume the authoritative simulation state, not an independently maintained animation cooldown.
- Regular enemy animation time is `e.t`, which advances by `enemy_dt` each step (`sim/step.rs`). Boss articulation uses the same enemy clock. During Time Slow, attack telegraphs, their poses and enemy-local motion slow together.
- Reduced motion sets that clock to 0 for both regular enemies and bosses (`render/world.rs`, `et = if rm { 0.0 } else { e.t }`). Every time-driven sway, flap, orbit and pulse therefore stops. Windup values still come from simulation state, so telegraphs remain visible.
- `windup` is normalized from the active `EnemySubState` timer and its named duration (`enemy_windup_strength` in `render/world.rs`). Each floor warning uses the same locked target, heading or lane consumed by the attack resolution.
- Player hull, visor, eyes, antenna, side thrusters and exhaust are transformed by the same 3D heading and isometric camera. Facial details are culled when the face turns away; no face is drawn as a screen-space overlay.

## Player pod

| State | Model / detail response |
| --- | --- |
| Cruise | Slight 3D hover and restrained engine pulse driven by the pod's motion clock (`motion_t`). |
| Turn | Complete pod yaw follows player facing; the visor, beacon, side engines and rear engine rotate as one mesh. |
| Boost | Three physical exhaust tongues extend from the rear, lengths 7, 11 and 7 units; the central tongue is longest. Exhaust glow is brighter and warmer. |
| Hit / concern | Existing face expression and hull flash use player visual state; the worried face shows at 30% HP or less. Rear and side parts retain the same world transform. |
| Shield | A restrained outer ring, a faint fill, and an orbit arc indicate active shield without covering the hull. |
| Laser | Weapon state adds a small ring to the pod's physical center. |
| Reduced motion | Engine pulse, boost flicker, eye movement (gaze target fixed at zero) and shield pulse are frozen; heading and ability state remain visible. **Not frozen:** the shield orbit arc in `draw_player_pod` still advances with time. This does not match the other reduced-motion rules. It is a code item to decide, not a stated design choice. |

## Regular enemy states

| Enemy | Idle / traversal | Telegraph / committed attack | Recovery / role cue |
| --- | --- | --- | --- |
| Chaser | Its arrowhead follows velocity with a short turn blend and low pitch/roll. | Nose core brightens during the lunge windup and stays aligned to the committed lunge vector. | Lunge indicator clears when its actual windup/run state ends. |
| Bomber | Symmetric four-arm mine layer keeps a stable heading with its actual movement direction; central furnace strobe remains subdued. | Body core strobe accelerates and the amber floor ring grows around its locked blast center and full blast radius. | Fuse projectile and its own warning finish on the shared fuse clock. |
| Ranged | Pointed gunship tracks its target lane with a mild yaw blend. | Both cannon wells lift and draw back from the normalized charge value; muzzle light grows with the same progress. | Muzzle charge falls when windup ends and attack cooldown begins. |
| Sniper | Long rail craft tracks its actual aim vector. | Barrel extends and brightens with lock progress; floor reticle uses the locked point, and its color changes at lock. | Lock reticle disappears when the windup leaves the sniper state. |
| Tank | Planted chassis remains heavy; visual core stays cool. | Cannons recoil and muzzle charge grows from tank windup; brace vents and ring express the timed push. | Push ring fades from `push_t`; cannon recoil resets with windup. |
| Charger | Articulated claws and turbines follow heading. | Claws curl toward its locked lane, then reach forward during charge; thrust rises only in the charging state. | Recovery restores the claw pose without moving the already committed aim direction. |
| Spitter | Paired acid sacs breathe subtly. | Both reservoir bubbles rise and enlarge from normalized windup; the head marker remains attached to the model. | Acid core and floor warning end with the projectile launch state. |
| Flyer | Both wings flap around their physical hinges; lift engines respond to speed. | Nose light and attack marker brighten during the actual windup. | Wing cycle returns to idle; reduced motion holds a clear neutral wing pose. |
| Engineer | Two pincer arms sway around fixed shoulders. | Pincers lift and close from actual windup while the floor support radius charges at the exact selected destination. | Charge marker and arm pose clear after the repair shot is emitted. |
| Swarm fighter | Small wings follow its flock movement clock; orbit lane remains separate from facing. | Eye and body accents sharpen as its own swarm controller moves through encircle, surge telegraph, surge and regroup. | Same-subgroup formation supplies its destination; general enemy formations do not pull it out of the swarm lane. |
| Egg sac | Low anchored body uses a slow neutral pulse. | Core urgency and sac squash rise from hatch countdown (4.0 s in phase 0, 3.0 s after); exact legal summon positions use the boss AI's saved target list. | On hatch, the sac is marked dead and spawns three swarm fighters around its position, subject to the non-boss cap. The sac is also removed if its health reaches zero. |

## Boss poses and attack cues

Boss model functions read the live `EnemySubState`, phase, rage flag, locked heading and normalized windup. These are high-level art contracts, not extra gameplay timers.

| Boss | Distinct pose sequence |
| --- | --- |
| Storm Sovereign | Teleport-out → arrival → ring charge → strike. Storm lanes are visible before damage and fan out by phase. |
| Prisma Overlord | Beam charge → sweep; final phase folds the wings during warning, opens them for the matching five-lane fan, then recovers. |
| Forge Warden | Arms load during the spike-array telegraph; floor spike markers match the chosen pattern positions. |
| Brood Matriarch | Brood, swarm and volley telegraphs each have a different wing/forearm pose; summon indicators mark the exact legal, separated spawn points. |
| Gorgon Juggernaut | Locks a world direction, leans into charge, hits the boundary or target lane, then holds the impact pulse and recovery. A second rush goes back through a separate telegraph state. |
| Ocular Abyss | Aim and fan rails brighten during the real salvo; every visible ring or rail is matched to damage geometry. The non-damaging phantom radial cue is removed. |
| Origin Nexus | Core compresses toward the pulse; warning and damage rings share a committed location and are inserted atomically. |
| Eclipse Archon | Crown opens on charge/burst, then turns toward the locked direction; armor blades, orbit rings and safe-gap cue rotate as one world heading. |

Boss phase transitions cancel an unlaunched telegraph, clear its linked beam where applicable, reset the new phase with a brief recovery floor (0.35 s), and let launched hazards finish under their existing warning. Death removes hazards owned by that boss; surviving adds retain their own attacks.

## Current render integration

`draw_enemy_model_posed` consumes `Enemy::attack_phase()`, active/recovering/dodging/stunned flags, `dodge_side`, `engineer_bolt_mode`, `support_pulse`, `spitter_wide`, `tank_burst_active`, `swarm_surging`, and `colorblind` alongside `e.t` and eased `windup`. `draw_boss_model_posed` also receives `colorblind`. The backwards-compatible `draw_enemy_model` and `draw_boss_model` delegate to them with neutral defaults for preview and legacy test callers.

All 11 regular enemies and all 8 bosses render with:
- **Distinct 3D armor liveries, elite trim, and colorblind tinting**: each regular enemy has its own hull armor livery (`chaser` crimson-charcoal, `bomber` hazard bronze/ochre, `ranged` cobalt navy, `sniper` royal indigo, `tank` olive-steel, `charger` rust-iron, `spitter` moss-olive, `flyer` silver-ice, `engineer` teal-mint with mint-emerald reactor, `swarm` plum-magenta, `egg_sac` bio-plum chitin). Elites blend `ShellLight` toward royal gold and `Accent` toward their affix color (`swift`, `warden`, `mender`, `shielded`, `splitter`, etc.) plus a small additive crown halo above the hull. Colorblind mode tints both regular enemy and boss 3D slots toward `enemy_color(b, true)`.
- **Hit flash** blended from `e.hit_flash_timer` toward bright warm-white on every mesh slot (keeping dark silhouettes intact during non-flashed frames).
- **Per-role locomotion cadence & ground footprint cues**: each role has its own hover/bob frequency, amplitude, altitude, and cruising pitch/roll signature (grounded Tank rumble, anchored Egg Sac, hunched Charger prowl, weaving Chaser, dead-still Sniper windup lock, high-altitude Flyer glide, buzzing Swarm, continuously spinning Bomber, and orbiting Engineer diagnostic beacon; all static/calm under `reduce_motion`). Ground shadows carry lightweight role-coded footprint markers (Tank armor brackets, Bomber hazard X ticks, Charger forward chevron, Sniper crosshairs, Engineer dotted ring & `+` cross, Spitter orbiting droplets, Flyer altitude drop-tether & projection ring, Chaser trailing chevrons, Ranged lateral stabilizers, Swarm minimal ring, Egg Sac pulsing root ring) plus an expanding spawn-in warp ring during `e.t < 0.28`.
- **Physical motion cues**: acceleration banking, sharp dodge-lean rolls, stun nose-droop/tremor, active lunge/charge/dash pitch-in, and recovery skid-brake pitch-back (all static/calm under `reduce_motion`).
- **Role-specific Rules v25 articulation & ability VFX**: Bomber spinning chassis, articulated bomb-clamp fins, and rising molten payload; Tank continuous moving tread thrum, reactive surge cheek plates, staggered burst recoil, and directional frontal armor arc; Engineer orbiting mint-emerald beacon node, splayed Arc-Bolt claw pose with bridging electric arc, and support beacon halo; Spitter out-of-phase cruising bubble pumping and wide vs narrow nozzle splay; Ranged & Sniper rear thrusters, Sniper lock-on stabilizer fins and recovery recoil; Charger stalking horn-jaw breathing, turbine pulse, and horn-splay skid-brake with ground sparks; Chaser swept lunge dive and dodge fins; Flyer wide gliding wing sweeps and dash wings; Swarm fast buzz, surge tuck, and thruster; Egg Sac imminent-hatch embryonic spines.
- **Boss Rules v25 choreography & rage escalation**: Consistent crimson-hot `rage` and phase energy escalation across all 8 bosses; Storm Sovereign crystal collapse/flare/spiral + crackling inter-crystal arcs + tripwire Tesla pylons; Prisma Overlord wide crystal-deploy pose, eye slit flare, and counter-rotating `RefractionNode` prisms; Forge Warden rotating toothed back cogwheel, overhead slag heave, asymmetric summon pose, bubbling `molten_pool` spots, and forged `"spike"` caltrops; Brood Matriarch swoop dive, artillery wing lift, and rally spread; Gorgon Juggernaut rearing `BruteSeismicWindup`, overhead `BruteBoulderWindup`, and flaring exhaust stacks; Ocular Abyss cage/scissor/meteor tentacle choreography, pupil narrowing, and pylon-crowned `ArenaCage`; Origin Nexus phalanx halo/stakes flare, faceted `PhalanxSpear` lock reticles, and chain-linked `nexus_stake` pylons; Eclipse Archon totality corona halo, contracting inner ring, accretion swirl, and bladed `boomerang_lance` glaives.
- **Signature enemy projectiles**: dedicated `tank` siege shell, crackling `engineer` Arc-Bolt, veined `egg_pod`, magma-fissured `slag_boulder`, bladed `boomerang_lance`, faceted `spear`, and star-glinted `boss` comet orbs.

Character geometry remains modularized under `render/models3d/player.rs`, `render/models3d/enemies/`, and `render/models3d/bosses/`. Render code reads simulation state for presentation only and never writes it.

## Review checklist

- Compare silhouettes at all eight headings with the relevant entry in `docs/design/CHARACTER_ART_SPECIFICATIONS.md`.
- Confirm the rendered face can disappear naturally, model attachments share the model transform, and projected mesh silhouettes remain stable across headings.
- Compare attack progress and floor geometry with the corresponding state timer and resolved damage location.
- Review reduced-motion poses with the same attack states; a static pose must still tell the player where damage will occur.
- Final GPU review, bloom/occlusion judgment and in-game animation review remain deferred until the user requests that review.
