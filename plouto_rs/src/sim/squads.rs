//! Enemy duties, squads and positioning.
//!
//! `ENEMY_CARDS` says what every enemy is for. Waves are split into squads of mixed duties, each
//! squad takes its own side of the player, and every member gets a post that suits its duty.
//! `locomotion` then travels to the post along a curve. Attacks stay in `behaviors`.
//!
//! To add an enemy: add its card here, its attack in `behaviors`, and its `Kinematics`. Spawning,
//! squad choice and positioning follow from the card. See `docs/design/ADDING_ENEMIES.md`.

use std::f32::consts::{PI, TAU};

use crate::sim::ai_skill::AiSkill;
use crate::sim::bulwark;
use crate::sim::enemy::{swarm_formation_key, Enemy, EnemyRole};
use crate::sim::math::{clamp_entity_to_map, Vec2};
use crate::sim::perception::Perception;
use crate::sim::state::SimState;
use crate::sim::steer::{resolve_arena_slot, safe_dir};

pub const MAX_SQUADS: usize = 4;

/// What an enemy is for. This decides where it stands in a squad and what it does on its turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Duty {
    /// Stands between the player and the squad, and walks the line forward.
    Vanguard,
    /// Waits on a flank, then dives in on the squad's turn.
    Striker,
    /// Sweeps from side to side and never settles.
    Skirmisher,
    /// Shoots from middle distance at crossing angles.
    Gunner,
    /// Shoots from far behind the squad.
    Marksman,
    /// Takes ground away with mines and bombs on the player's way out.
    Controller,
    /// Moves as one pack under its own controller (`SwarmBrain`).
    Horde,
}

#[derive(Debug, Clone, Copy)]
pub struct EnemyCard {
    pub key: &'static str,
    pub role: EnemyRole,
    pub duty: Duty,
    /// Spawn class in `level::ENEMY_CLASSES`, and this enemy's share of it.
    pub class: &'static str,
    pub share: f32,
    pub threat: i32,
    /// Nearest and farthest distance from the player it likes to stand at.
    pub band: [f32; 2],
    /// Distance it closes to on its squad's turn. Must be inside its attack range.
    pub press: f32,
}

const fn card(
    key: &'static str,
    role: EnemyRole,
    duty: Duty,
    (class, share): (&'static str, f32),
    threat: i32,
    band: [f32; 2],
    press: f32,
) -> EnemyCard {
    EnemyCard { key, role, duty, class, share, threat, band, press }
}

pub const ENEMY_CARDS: &[EnemyCard] = &[
    card("tank", EnemyRole::Tank, Duty::Vanguard, ("bruisers", 1.0), 4, [165.0, 205.0], 110.0),
    card("sentinel", EnemyRole::Sentinel, Duty::Vanguard, ("sentinels", 1.0), 3, [165.0, 205.0], 125.0),
    card("splitter", EnemyRole::Splitter, Duty::Vanguard, ("mitosis", 1.0), 4, [100.0, 140.0], 85.0),
    card("tether", EnemyRole::Tether, Duty::Striker, ("twins", 1.0), 3, [180.0, 250.0], 180.0),
    card("burrower", EnemyRole::Burrower, Duty::Skirmisher, ("burrow", 1.0), 3, [170.0, 240.0], 165.0),
    card("harvester", EnemyRole::Harvester, Duty::Controller, ("harvest", 1.0), 3, [235.0, 310.0], 230.0),
    card("conductor", EnemyRole::Conductor, Duty::Marksman, ("maestro", 1.0), 4, [320.0, 400.0], 330.0),
    card("chaser", EnemyRole::Chaser, Duty::Striker, ("frontline", 1.0), 1, [185.0, 240.0], 0.0),
    card("charger", EnemyRole::Charger, Duty::Striker, ("frontline", 0.9), 2, [215.0, 265.0], 165.0),
    card("flyer", EnemyRole::Flyer, Duty::Skirmisher, ("pressure", 0.8), 3, [165.0, 245.0], 150.0),
    card("ranged", EnemyRole::Ranged, Duty::Gunner, ("gunline", 1.0), 2, [215.0, 290.0], 190.0),
    card("spitter", EnemyRole::Spitter, Duty::Gunner, ("pressure", 1.0), 3, [205.0, 275.0], 180.0),
    card("sniper", EnemyRole::Sniper, Duty::Marksman, ("marksmen", 1.0), 4, [330.0, 410.0], 340.0),
    card("engineer", EnemyRole::Engineer, Duty::Controller, ("control", 1.0), 3, [235.0, 310.0], 235.0),
    card("bomber", EnemyRole::Bomber, Duty::Controller, ("explosive", 1.0), 2, [215.0, 290.0], 200.0),
    card("swarm", EnemyRole::Swarm, Duty::Horde, ("swarmers", 1.0), 1, [80.0, 150.0], 0.0),
];

pub fn enemy_card(role: EnemyRole) -> Option<&'static EnemyCard> {
    ENEMY_CARDS.iter().find(|c| c.role == role)
}

/// Enemies that take posts in squads. Swarms, egg sacs and bosses steer themselves.
fn squad_card(role: EnemyRole) -> Option<&'static EnemyCard> {
    enemy_card(role).filter(|c| c.duty != Duty::Horde)
}

/// How a squad arranges its duties. Chosen from who is in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Formation {
    /// Tanks in front, guns behind them.
    Phalanx,
    /// Guns far apart, so their fire crosses.
    Crossfire,
    /// Strikers on both flanks.
    Pincer,
    /// Fast movers sweeping around a small core.
    Hunt,
    /// Controllers close the way out while the rest press.
    Net,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Take posts and shoot from them.
    Stalk,
    /// Strikers dive, tanks advance, guns shift to a new angle.
    Press,
    /// Fall back and give the player a gap.
    Regroup,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Squad {
    pub formation: Formation,
    pub phase: Phase,
    pub timer: f32,
    /// Side of the player this squad holds, as a world angle.
    pub bearing: f32,
    pub lane: usize,
    pub members: usize,
    turns: u32,
}

/// Everything the planner remembers between steps. Stored on `SimState` and hashed in replays.
#[derive(Debug, Clone, PartialEq)]
pub struct SquadState {
    pub squads: [Option<Squad>; MAX_SQUADS],
    /// Smoothed player position that posts are measured from.
    pub anchor: Vec2,
    /// Direction the first squad cuts off: where the player is heading.
    pub front: f32,
    /// How often squads press: 1 is normal (see `sim/sectors.rs`).
    pub tempo: f32,
    lane_timer: f32,
    camp_pos: Vec2,
    camp_time: f32,
}

impl SquadState {
    pub fn new(player_pos: Vec2) -> Self {
        Self {
            tempo: 1.0,
            squads: [None, None, None, None],
            anchor: player_pos,
            front: 0.0,
            lane_timer: 0.0,
            camp_pos: player_pos,
            camp_time: 0.0,
        }
    }
}

/// Where one enemy should stand this step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Post {
    /// Centre of the curve it travels on: the smoothed player position.
    pub anchor: Vec2,
    pub pos: Vec2,
    /// Diving in: take the short way instead of circling to the post first.
    pub diving: bool,
}

// Squad sides, in degrees from the way the player is heading. There is always a gap to escape by.
const LANES: [&[f32]; MAX_SQUADS + 1] =
    [&[], &[0.0], &[-20.0, 125.0], &[0.0, 100.0, -100.0], &[-25.0, 50.0, 125.0, -100.0]];
const BEARING_TURN: f32 = 0.95;
const FRONT_TURN: f32 = 1.25;
/// A player who stands still is slowly circled.
const IDLE_DRIFT: f32 = 0.22;
const LANE_REVIEW_S: f32 = 2.2;
const ANCHOR_TAU: f32 = 0.18;
const STALK_S: f32 = 2.2;
const PRESS_S: f32 = 3.4;
const REGROUP_S: f32 = 1.3;
const CAMP_RADIUS: f32 = 115.0;
const CAMP_S: f32 = 3.0;
const SWARM_CONTROL_RANGE: f32 = 270.0;
const SWARM_SIDES: [f32; 3] = [65.0, -75.0, 170.0];

/// The last few enemies of a wave stop keeping their distance after this long without a kill.
pub const STRAGGLERS: usize = 4;
const LULL_S: f32 = 16.0;
const LULL_RAMP_S: f32 = 20.0;
const HURRY_MAX: f32 = 0.55;
/// If that does not end it, they grow faster still, so nobody can be led in circles for ever.
const CHASE_S: f32 = 45.0;
const CHASE_RAMP_S: f32 = 30.0;
const CHASE_EXTRA: f32 = 1.2;

/// Keeps the end of a wave from turning into a chase nobody wins: the last enemies speed up, and
/// Menders with only Menders left to mend join the fight.
pub fn rouse_stragglers(state: &mut SimState, dt: f32) {
    let alive = state.enemies.iter().filter(|e| !e.is_dead && e.hp > 0).count();
    if alive != state.wave_lull_count {
        state.wave_lull_count = alive;
        state.wave_lull = 0.0;
    }
    state.wave_lull += dt;
    let boss = state.enemies.iter().any(Enemy::is_boss);
    let hurry = if boss || alive > STRAGGLERS {
        0.0
    } else {
        ((state.wave_lull - LULL_S) / LULL_RAMP_S).clamp(0.0, 1.0) * HURRY_MAX
            + ((state.wave_lull - CHASE_S) / CHASE_RAMP_S).clamp(0.0, 1.0) * CHASE_EXTRA
    };
    let mends = |e: &Enemy| e.is_elite && e.elite_affix == "mender";
    let lone = state.enemies.iter().all(mends);
    for enemy in &mut state.enemies {
        enemy.ai.hurry = hurry;
        enemy.ai.lone_mender = lone;
    }
}

pub fn wrap_pi(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

fn angle_of(v: Vec2) -> f32 {
    v.y.atan2(v.x)
}

fn turn_towards(from: f32, to: f32, max: f32) -> f32 {
    wrap_pi(from + wrap_pi(to - from).clamp(-max, max))
}

/// Squads for a group of this size: one up to 6 enemies, four from 17.
pub fn squad_count(enemies: usize) -> usize {
    ((enemies + 3) / 5).clamp(1, MAX_SQUADS)
}

/// Splits a wave into squads. Duties are dealt out one by one, so each squad gets a mix.
/// Returns a squad for every enemy, or `None` for enemies that do not join squads.
pub fn muster(roles: &[EnemyRole]) -> Vec<Option<u8>> {
    let mut order: Vec<(Duty, usize)> = roles
        .iter()
        .enumerate()
        .filter_map(|(i, &role)| squad_card(role).map(|c| (c.duty, i)))
        .collect();
    order.sort_unstable();
    let squads = squad_count(order.len());
    let mut out = vec![None; roles.len()];
    for (n, (_, i)) in order.into_iter().enumerate() {
        out[i] = Some((n % squads) as u8);
    }
    out
}

pub fn choose_formation(duties: &[Duty]) -> Formation {
    let count = |duty| duties.iter().filter(|d| **d == duty).count();
    let guns = count(Duty::Gunner) + count(Duty::Marksman);
    let control = count(Duty::Controller);
    if count(Duty::Vanguard) > 0 && guns + control > 0 {
        Formation::Phalanx
    } else if count(Duty::Skirmisher) > 0 && count(Duty::Skirmisher) >= guns {
        Formation::Hunt
    } else if guns >= 2 {
        Formation::Crossfire
    } else if control > 0 {
        Formation::Net
    } else {
        Formation::Pincer
    }
}

/// Angle in degrees from the squad's side for member `i` of `n` with the same duty.
fn seat_angle(formation: Formation, duty: Duty, i: usize, n: usize) -> f32 {
    let centred = i as f32 - (n as f32 - 1.0) * 0.5;
    let side = if i % 2 == 0 { 1.0 } else { -1.0 };
    let rank = (i / 2) as f32;
    match duty {
        Duty::Vanguard => centred * 20.0,
        Duty::Striker => {
            let base = match formation {
                Formation::Pincer => 48.0,
                Formation::Phalanx => 44.0,
                _ => 30.0,
            };
            side * (base + rank * 15.0)
        }
        Duty::Skirmisher => side * (24.0 + rank * 26.0),
        Duty::Gunner => match formation {
            Formation::Crossfire => side * (40.0 + rank * 15.0),
            Formation::Phalanx => centred * 24.0,
            _ => side * (16.0 + rank * 16.0),
        },
        Duty::Marksman => match formation {
            Formation::Crossfire => side * -22.0,
            _ => side * (9.0 + rank * 16.0),
        },
        Duty::Controller => match formation {
            Formation::Net => side * (58.0 + rank * 18.0),
            _ => side * (30.0 + rank * 18.0),
        },
        Duty::Horde => 0.0,
    }
}

/// Which lane each living squad takes, so that together they travel as little as possible.
fn assign_lanes(angles: &[f32], lanes: &[f32]) -> Vec<usize> {
    fn search(
        angles: &[f32],
        lanes: &[f32],
        taken: &mut Vec<usize>,
        cost: f32,
        best: &mut (f32, Vec<usize>),
    ) {
        if taken.len() == angles.len() {
            if cost < best.0 - 1e-4 {
                *best = (cost, taken.clone());
            }
            return;
        }
        for lane in 0..lanes.len() {
            if !taken.contains(&lane) {
                let step = wrap_pi(lanes[lane] - angles[taken.len()]).abs();
                taken.push(lane);
                search(angles, lanes, taken, cost + step * step, best);
                taken.pop();
            }
        }
    }
    let mut best = (f32::INFINITY, (0..angles.len()).collect());
    search(angles, lanes, &mut Vec::new(), 0.0, &mut best);
    best.1
}

/// Gives every enemy without a squad a place, and folds squads down to one survivor into another.
fn update_membership(enemies: &mut [Enemy], state: &mut SquadState) {
    let mut counts = [0usize; MAX_SQUADS];
    let mut newcomers = Vec::new();
    for (i, e) in enemies.iter().enumerate() {
        if e.is_dead || e.hp <= 0 || squad_card(e.role).is_none() {
            continue;
        }
        match e.ai.squad {
            Some(s) if (s as usize) < MAX_SQUADS => counts[s as usize] += 1,
            _ => newcomers.push(i),
        }
    }
    if !newcomers.is_empty() {
        if counts.iter().all(|&n| n == 0) {
            let roles: Vec<EnemyRole> = newcomers.iter().map(|&i| enemies[i].role).collect();
            for (&i, squad) in newcomers.iter().zip(muster(&roles)) {
                enemies[i].ai.squad = squad;
                counts[squad.unwrap_or(0) as usize] += 1;
            }
        } else {
            for i in newcomers {
                let smallest = (0..MAX_SQUADS)
                    .filter(|&s| counts[s] > 0)
                    .min_by_key(|&s| counts[s])
                    .unwrap_or(0);
                enemies[i].ai.squad = Some(smallest as u8);
                counts[smallest] += 1;
            }
        }
    }
    for lone in 0..MAX_SQUADS {
        let host = (0..MAX_SQUADS)
            .filter(|&s| s != lone && counts[s] > 0)
            .min_by_key(|&s| counts[s]);
        if let (1, Some(host)) = (counts[lone], host) {
            for e in enemies.iter_mut().filter(|e| e.ai.squad == Some(lone as u8)) {
                e.ai.squad = Some(host as u8);
            }
            counts[host] += 1;
            counts[lone] = 0;
        }
    }
    for (slot, &members) in state.squads.iter_mut().zip(&counts) {
        match slot {
            _ if members == 0 => *slot = None,
            Some(squad) => squad.members = members,
            None => {
                *slot = Some(Squad {
                    formation: Formation::Pincer,
                    phase: Phase::Stalk,
                    timer: f32::NAN,
                    bearing: f32::NAN,
                    lane: 0,
                    members,
                    turns: 0,
                });
            }
        }
    }
}

/// Plans one step: updates the squads and returns a post for every enemy that has one.
#[allow(clippy::too_many_arguments)]
pub fn plan_posts(
    enemies: &mut [Enemy],
    state: &mut SquadState,
    perception: &Perception,
    skill: &AiSkill,
    wave: i32,
    room_radius: f32,
    map_type: &str,
    now: f32,
    dt: f32,
) -> Vec<Option<Post>> {
    let mut posts = vec![None; enemies.len()];
    let dt = dt.max(0.0);
    update_membership(enemies, state);

    // The anchor trails the player a little, so dashes and jitter do not shake every post.
    let jump = perception.player_pos - state.anchor;
    if jump.length() > 600.0 {
        state.anchor = perception.player_pos;
    } else {
        state.anchor += jump * (1.0 - (-dt / ANCHOR_TAU).exp());
    }
    let speed = perception.smoothed_vel.length();
    state.front = if speed > 45.0 {
        let heading = angle_of(perception.smoothed_vel);
        turn_towards(state.front, heading, FRONT_TURN * skill.coordination * dt)
    } else {
        wrap_pi(state.front + IDLE_DRIFT * dt)
    };
    // A player who camps in one spot is squeezed until they move.
    if (perception.player_pos - state.camp_pos).length() > CAMP_RADIUS {
        state.camp_pos = perception.player_pos;
        state.camp_time = 0.0;
    } else {
        state.camp_time += dt;
    }
    let squeeze = ((state.camp_time - CAMP_S) / 3.0).clamp(0.0, 1.0);

    // Swarm packs come in from three sides; close to the player their own controller takes over.
    for (i, e) in enemies.iter().enumerate() {
        let far = (e.pos - state.anchor).length() > SWARM_CONTROL_RANGE;
        if e.role == EnemyRole::Swarm && !e.is_dead && e.hp > 0 && far {
            let (pack, lane) = swarm_formation_key(e);
            let spread = (lane as f32 * 0.37).fract() * 0.5 - 0.25;
            let bearing = state.front + SWARM_SIDES[pack.min(2)].to_radians() + spread;
            let pos = state.anchor + Vec2::new(bearing.cos(), bearing.sin()) * 235.0;
            let pos = clamp_entity_to_map(pos, room_radius, e.radius + 6.0, map_type);
            posts[i] = Some(Post { anchor: state.anchor, pos, diving: false });
        }
    }

    let alive: Vec<usize> = (0..MAX_SQUADS).filter(|&s| state.squads[s].is_some()).collect();
    if alive.is_empty() {
        return posts;
    }

    // Sides. Squads hold different sides, and swap only when that shortens the trip.
    let centre = |s: usize, enemies: &[Enemy]| {
        let members = enemies.iter().filter(|e| e.ai.squad == Some(s as u8) && e.hp > 0);
        let sum = members.fold(Vec2::ZERO, |sum, e| sum + safe_dir(e.pos - state.anchor, Vec2::ZERO));
        angle_of(sum)
    };
    let lanes: Vec<f32> = LANES[alive.len()]
        .iter()
        .map(|deg| wrap_pi(state.front + deg.to_radians()))
        .collect();
    state.lane_timer -= dt;
    let fresh = alive.iter().any(|&s| state.squads[s].as_ref().is_some_and(|q| q.bearing.is_nan()));
    let stale = alive.iter().any(|&s| state.squads[s].as_ref().is_some_and(|q| q.lane >= lanes.len()));
    if state.lane_timer <= 0.0 || fresh || stale {
        state.lane_timer = LANE_REVIEW_S;
        let angles: Vec<f32> = alive.iter().map(|&s| centre(s, enemies)).collect();
        for ((&s, lane), &angle) in alive.iter().zip(assign_lanes(&angles, &lanes)).zip(&angles) {
            if let Some(squad) = state.squads[s].as_mut() {
                squad.lane = lane;
                if squad.bearing.is_nan() {
                    squad.bearing = angle;
                    // Squads arrive one after another.
                    squad.timer = STALK_S * (0.6 + 0.55 * s as f32) / skill.coordination;
                }
            }
        }
    }

    // Turns. Only some squads press at once, so there is always something to answer and a way out.
    let limit = if wave >= 10 && alive.len() >= 3 { 2 } else { 1 } + usize::from(squeeze > 0.5)
        + usize::from(state.tempo > 1.5);
    let mut pressing = alive
        .iter()
        .filter(|&&s| state.squads[s].as_ref().is_some_and(|q| q.phase == Phase::Press))
        .count();
    for &s in &alive {
        let Some(squad) = state.squads[s].as_mut() else { continue };
        let target = lanes[squad.lane.min(lanes.len() - 1)];
        squad.bearing = turn_towards(squad.bearing, target, BEARING_TURN * skill.coordination * dt);
        squad.timer -= dt;
        if squad.timer > 0.0 {
            continue;
        }
        let vary = 0.85 + 0.3 * (squad.turns as f32 * 0.618 + s as f32 * 0.37).fract();
        (squad.phase, squad.timer) = match squad.phase {
            Phase::Stalk if pressing >= limit || perception.breathing_room_left > 0.0 => {
                (Phase::Stalk, 0.25)
            }
            Phase::Stalk => {
                pressing += 1;
                squad.turns += 1;
                (Phase::Press, PRESS_S * vary)
            }
            Phase::Press => (Phase::Regroup, REGROUP_S * vary / state.tempo),
            Phase::Regroup => (Phase::Stalk, STALK_S * vary / skill.coordination / state.tempo),
        };
    }

    for &s in &alive {
        let mut members: Vec<(Duty, i64, usize)> = enemies
            .iter()
            .enumerate()
            .filter(|(_, e)| e.ai.squad == Some(s as u8) && !e.is_dead && e.hp > 0)
            .filter_map(|(i, e)| squad_card(e.role).map(|c| (c.duty, e.spawn_index, i)))
            .collect();
        members.sort_unstable();
        let duties: Vec<Duty> = members.iter().map(|m| m.0).collect();
        let Some(squad) = state.squads[s].as_mut() else { continue };
        squad.formation = choose_formation(&duties);
        let squad = squad.clone();
        let shield = members.iter().find(|m| m.0 == Duty::Vanguard).map(|m| enemies[m.2].pos);
        // A raised shield is something to shoot from behind.
        let cover = members
            .iter()
            .find(|m| m.0 == Duty::Vanguard && bulwark::is_up(&enemies[m.2]))
            .map(|m| enemies[m.2].pos);
        for (n, &(duty, _, i)) in members.iter().enumerate() {
            let seat = n - duties.iter().position(|d| *d == duty).unwrap_or(0);
            let same = duties.iter().filter(|d| **d == duty).count();
            let e = &enemies[i];
            let Some(card) = squad_card(e.role) else { continue };
            let mut angle = seat_angle(squad.formation, duty, seat, same).to_radians();
            // Members spread through their band instead of lining up on one ring.
            let depth = (0.2 + 0.31 * seat as f32 + e.seed * 0.05).fract();
            let mut radius = card.band[0] + (card.band[1] - card.band[0]) * depth;
            radius += 12.0 * (now * 0.8 + e.seed).sin();
            let mut diving = false;
            match duty {
                Duty::Skirmisher => {
                    let sweep = (now * 0.62 + seat as f32 * 2.1).sin();
                    angle += sweep * 0.95;
                    radius -= sweep.abs() * 18.0;
                }
                Duty::Gunner | Duty::Marksman => angle += 0.10 * (now * 0.45 + e.seed).sin(),
                _ => angle += 0.06 * (now * 0.7 + e.seed).sin(),
            }
            match squad.phase {
                Phase::Stalk => {}
                Phase::Press => match duty {
                    // Up to half of a large group dives at a time; the others hold the flank.
                    Duty::Striker if same <= 2 || (seat + squad.turns as usize) % 2 == 0 => {
                        radius = card.press;
                        diving = true;
                    }
                    Duty::Vanguard => radius = card.press,
                    Duty::Gunner | Duty::Marksman => {
                        let flip = if (seat + squad.turns as usize) % 2 == 0 { 1.0 } else { -1.0 };
                        angle += flip * 0.38;
                        radius = radius * 0.5 + card.press * 0.5;
                    }
                    Duty::Controller => angle *= 1.35,
                    _ => {}
                },
                Phase::Regroup => radius *= 1.18,
            }
            if !diving {
                radius *= 1.0 - 0.22 * squeeze;
            }
            let escort = e.is_elite && e.elite_affix == "warden";
            let bearing = squad.bearing + if escort { 0.0 } else { angle };
            let mut pos = state.anchor + Vec2::new(bearing.cos(), bearing.sin()) * radius;
            let pad = e.radius + 6.0;
            let depth_behind = match (duty, e.role) {
                (Duty::Gunner, _) => Some(62.0),
                (Duty::Marksman, _) => Some(118.0),
                (Duty::Controller, EnemyRole::Engineer) => Some(90.0),
                _ => None,
            };
            if let (Some(cover), Some(behind)) = (cover, depth_behind) {
                let post = bulwark::shadow_post(cover, state.anchor, behind, seat, same);
                pos = clamp_entity_to_map(post, room_radius, pad, map_type);
            } else if let (Duty::Controller, EnemyRole::Engineer, Some(tank)) = (duty, e.role, shield) {
                // Engineers repair and cover the tank, so they walk behind it.
                pos = tank + safe_dir(tank - state.anchor, Vec2::new(1.0, 0.0)) * 78.0;
                pos = clamp_entity_to_map(pos, room_radius, pad, map_type);
            } else if radius > 60.0 {
                pos = resolve_arena_slot(
                    e.pos, state.anchor, bearing, radius, pad, room_radius, map_type, e.spawn_index,
                );
            }
            posts[i] = Some(Post { anchor: state.anchor, pos, diving });
        }
    }
    posts
}

/// Velocity that carries an enemy to its post along a curve around the player, in place of a
/// straight line through them. `side` remembers which way round it is going.
pub fn travel_velocity(from: Vec2, post: &Post, speed: f32, side: &mut f32) -> Vec2 {
    let rel = from - post.anchor;
    let goal = post.pos - post.anchor;
    let (r, goal_r) = (rel.length().max(1.0), goal.length());
    let out = rel * (1.0 / r);
    let tangent = Vec2::new(-out.y, out.x);
    let mut turn = if goal_r < 24.0 { 0.0 } else { wrap_pi(angle_of(goal) - angle_of(rel)) };
    // Do not change direction half-way when the post is on the far side.
    if turn.abs() > 2.3 && *side != 0.0 && turn.signum() != *side {
        turn += *side * TAU;
    }
    *side = if turn.abs() > 0.05 { turn.signum() } else { 0.0 };

    // Stay out on a wide arc until roughly on the right bearing, then close in.
    let far = ((turn.abs() - 0.35) / 1.4).clamp(0.0, 1.0);
    let arc_r = if post.diving { goal_r } else { goal_r.max(230.0) * (1.0 + 0.18 * far) };
    let hold_r = goal_r + (arc_r - goal_r) * far;
    // Far away, coming closer matters more than the bearing, so the path is a spiral.
    let along = turn * r.min(hold_r + 40.0);
    let inward = hold_r - r;
    let trip = (along * along + inward * inward).sqrt();
    if trip < 1e-3 {
        return Vec2::ZERO;
    }
    // Hurry when far out of position and well away from the player; ease in at the post.
    let sprint = ((trip - 90.0) / 260.0).clamp(0.0, 1.0) * ((r - 170.0) / 90.0).clamp(0.0, 1.0);
    let pace = speed * (1.0 + 0.75 * sprint) * (trip / 55.0).min(1.0);
    // Going round comes first; the radius closes as the bearing settles.
    let close = 1.0 - 0.45 * far;
    let dir = safe_dir(tangent * along + out * (inward * close), out);
    dir * pace
}
