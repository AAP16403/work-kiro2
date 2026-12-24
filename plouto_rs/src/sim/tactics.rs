use crate::sim::config::MAP_CROSS;
use crate::sim::director::ROLE_SLOTS;
use crate::sim::enemy::{Enemy, EnemyRole, EnemySubState};
use crate::sim::math::{arena_edge_normal, clamp_entity_to_map, perp, Vec2};
use crate::sim::perception::Perception;
use crate::sim::steer::safe_dir;

/// Hand-crafted squad pairing permutations that activate coordinated
/// formation, target selection, and attack-director interactions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SquadPermutation {
    /// Tank + Ranged/Sniper: Tanks intercept player intent vector & surge as shooters lock.
    PhalanxScreen,
    /// Bomber/Charger + Sniper: Opener forces a sidestep; Sniper locks onto the escape side.
    FlushAndExecute,
    /// Ranged + Spitter: Opposing 75–90° crossfire wings; wide fan + cutoff twin-shot.
    KillboxCrossfire,
    /// Chaser/Charger + Bomber: Melee herds player velocity while Bomber cuts the open exit.
    AnvilAndHammer,
    /// Engineer + Charger/Chaser: Engineer flanks locked charge lanes & chokepoints with mines.
    MinefieldFunnel,
    /// Engineer + Tank: Engineer hugs behind Tank within shield-pulse range & mines flanks.
    MobileBastion,
    /// Engineer + Bomber: Opposite +28°/-28° arcs denying dual pockets while keeping one exit.
    ZoneDenialGrid,
    /// Tank + Swarm: Tank breaches front while Swarm stages behind and splits around shoulders.
    BreachAndFlood,
    /// Flyer + Chaser/Charger: Ground melee presses head-on while Flyer intercepts retreat line.
    ScissorsDive,
    /// Swarm + Ranged/Sniper: Swarm claims melee surge while shooters angle down the kite line.
    PinAndPelt,
    /// Flyer + Spitter/Sniper: Flyer orbits opposite quadrant to pull aim off the gunline.
    HighLowPinch,
    /// Chaser + Ranged: Dual melee flanks + Ranged baseline twin-shot cutoff (early signature).
    FlushAndFire,
}

impl SquadPermutation {
    pub const ALL: [SquadPermutation; 12] = [
        Self::PhalanxScreen,
        Self::FlushAndExecute,
        Self::KillboxCrossfire,
        Self::AnvilAndHammer,
        Self::MinefieldFunnel,
        Self::MobileBastion,
        Self::ZoneDenialGrid,
        Self::BreachAndFlood,
        Self::ScissorsDive,
        Self::PinAndPelt,
        Self::HighLowPinch,
        Self::FlushAndFire,
    ];

    pub const fn color(self) -> [u8; 3] {
        match self {
            Self::PhalanxScreen | Self::MobileBastion => [110, 215, 255],
            Self::FlushAndExecute | Self::AnvilAndHammer => [255, 160, 95],
            Self::KillboxCrossfire | Self::FlushAndFire => [255, 195, 110],
            Self::MinefieldFunnel | Self::ZoneDenialGrid => [110, 245, 185],
            Self::BreachAndFlood | Self::PinAndPelt => [255, 115, 145],
            Self::ScissorsDive | Self::HighLowPinch => [185, 145, 255],
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::PhalanxScreen => "PHALANX SCREEN",
            Self::FlushAndExecute => "FLUSH & EXECUTE",
            Self::KillboxCrossfire => "KILLBOX CROSSFIRE",
            Self::AnvilAndHammer => "ANVIL & HAMMER",
            Self::MinefieldFunnel => "MINEFIELD FUNNEL",
            Self::MobileBastion => "MOBILE BASTION",
            Self::ZoneDenialGrid => "ZONE DENIAL GRID",
            Self::BreachAndFlood => "BREACH & FLOOD",
            Self::ScissorsDive => "SCISSORS DIVE",
            Self::PinAndPelt => "PIN & PELT",
            Self::HighLowPinch => "HIGH-LOW PINCH",
            Self::FlushAndFire => "FLUSH & FIRE",
        }
    }
}

/// Persisted deterministic squad-tactic state stored on `SimState` and hashed in replays.
#[derive(Debug, Clone, PartialEq)]
pub struct SquadTacticState {
    pub active: [Option<SquadPermutation>; 2],
    pub hold_timer: f32,
    pub flush_trigger_timer: f32,
    pub flush_escape_dir: Vec2,
    pub active_charge_origin: Vec2,
    pub active_charge_dir: Vec2,
    pub active_charge_timer: f32,
    /// Subtle visual tactical link lines between cooperating squadmates (from_id, to_id, color).
    pub link_pairs: Vec<(u64, u64, [u8; 3])>,
}

impl Default for SquadTacticState {
    fn default() -> Self {
        Self {
            active: [None, None],
            hold_timer: 0.0,
            flush_trigger_timer: 0.0,
            flush_escape_dir: Vec2::new(1.0, 0.0),
            active_charge_origin: Vec2::ZERO,
            active_charge_dir: Vec2::new(1.0, 0.0),
            active_charge_timer: 0.0,
            link_pairs: Vec::new(),
        }
    }
}

/// Immutable per-tick tactical readout consumed by `behaviors.rs`, `steer.rs`, and `director.rs`.
#[derive(Debug, Clone)]
pub struct SquadContext {
    pub active: [Option<SquadPermutation>; 2],
    /// Direction pointing toward the player's most-open escape pocket (opposite nearby squad & wall pressure).
    pub player_escape_dir: Vec2,
    /// True when squadmates or arena walls are actively pressuring one side of the player.
    pub player_cornered: bool,
    pub flush_window_active: bool,
    pub flush_escape_dir: Vec2,
    pub active_charge_origin: Vec2,
    pub active_charge_dir: Vec2,
    pub active_charge_active: bool,
    pub shooter_winding: bool,
    pub tank_anchor_pos: Option<Vec2>,
    pub priority_vip_pos: Option<Vec2>,
}

impl Default for SquadContext {
    fn default() -> Self {
        Self {
            active: [None, None],
            player_escape_dir: Vec2::new(1.0, 0.0),
            player_cornered: false,
            flush_window_active: false,
            flush_escape_dir: Vec2::new(1.0, 0.0),
            active_charge_origin: Vec2::ZERO,
            active_charge_dir: Vec2::new(1.0, 0.0),
            active_charge_active: false,
            shooter_winding: false,
            tank_anchor_pos: None,
            priority_vip_pos: None,
        }
    }
}

impl SquadContext {
    #[inline]
    pub fn has(&self, perm: SquadPermutation) -> bool {
        self.active[0] == Some(perm) || self.active[1] == Some(perm)
    }

    /// Extra deterministic attack-director priority score to sequence opener -> follow-up combos.
    pub fn director_priority_bonus(&self, role: EnemyRole) -> f32 {
        let mut bonus = 0.0_f32;
        if self.has(SquadPermutation::FlushAndExecute) {
            if matches!(role, EnemyRole::Bomber | EnemyRole::Charger) && !self.flush_window_active {
                bonus += 1.25;
            }
            if role == EnemyRole::Sniper && self.flush_window_active {
                bonus += 1.6;
            }
        }
        if self.has(SquadPermutation::KillboxCrossfire) && role == EnemyRole::Spitter {
            bonus += 0.65;
        }
        if self.has(SquadPermutation::MinefieldFunnel)
            && role == EnemyRole::Engineer
            && self.active_charge_active
        {
            bonus += 1.1;
        }
        if self.has(SquadPermutation::PhalanxScreen) && role == EnemyRole::Tank {
            bonus += 0.55;
        }
        bonus
    }
}

fn permutation_score(perm: SquadPermutation, counts: &[usize; ROLE_SLOTS]) -> f32 {
    let chaser = counts[EnemyRole::Chaser.index()];
    let charger = counts[EnemyRole::Charger.index()];
    let ranged = counts[EnemyRole::Ranged.index()];
    let sniper = counts[EnemyRole::Sniper.index()];
    let bomber = counts[EnemyRole::Bomber.index()];
    let tank = counts[EnemyRole::Tank.index()];
    let spitter = counts[EnemyRole::Spitter.index()];
    let flyer = counts[EnemyRole::Flyer.index()];
    let engineer = counts[EnemyRole::Engineer.index()];
    let swarm = counts[EnemyRole::Swarm.index()];

    match perm {
        SquadPermutation::PhalanxScreen => {
            if tank > 0 && (ranged + sniper) > 0 {
                4.2 + (tank.min(2) + (ranged + sniper).min(3)) as f32 * 0.3
            } else {
                0.0
            }
        }
        SquadPermutation::FlushAndExecute => {
            if (bomber + charger) > 0 && sniper > 0 {
                4.1 + (bomber + charger + sniper).min(4) as f32 * 0.25
            } else {
                0.0
            }
        }
        SquadPermutation::KillboxCrossfire => {
            if ranged > 0 && spitter > 0 {
                3.9 + (ranged + spitter).min(4) as f32 * 0.25
            } else {
                0.0
            }
        }
        SquadPermutation::AnvilAndHammer => {
            if (chaser + charger) > 0 && bomber > 0 {
                3.8 + (chaser + charger + bomber).min(5) as f32 * 0.2
            } else {
                0.0
            }
        }
        SquadPermutation::MinefieldFunnel => {
            if engineer > 0 && (charger + chaser) > 0 {
                3.7 + (engineer + charger).min(4) as f32 * 0.25
            } else {
                0.0
            }
        }
        SquadPermutation::MobileBastion => {
            if engineer > 0 && tank > 0 {
                4.3 + (engineer + tank).min(4) as f32 * 0.25
            } else {
                0.0
            }
        }
        SquadPermutation::ZoneDenialGrid => {
            if engineer > 0 && bomber > 0 {
                3.85 + (engineer + bomber).min(4) as f32 * 0.2
            } else {
                0.0
            }
        }
        SquadPermutation::BreachAndFlood => {
            if tank > 0 && swarm >= 2 {
                4.0 + (tank + swarm.min(4)) as f32 * 0.2
            } else {
                0.0
            }
        }
        SquadPermutation::ScissorsDive => {
            if flyer > 0 && (chaser + charger) > 0 {
                3.65 + (flyer + chaser + charger).min(4) as f32 * 0.2
            } else {
                0.0
            }
        }
        SquadPermutation::PinAndPelt => {
            if swarm >= 2 && (ranged + sniper) > 0 {
                3.75 + (ranged + sniper).min(3) as f32 * 0.25
            } else {
                0.0
            }
        }
        SquadPermutation::HighLowPinch => {
            if flyer > 0 && (spitter + sniper) > 0 {
                3.7 + (flyer + spitter + sniper).min(4) as f32 * 0.2
            } else {
                0.0
            }
        }
        SquadPermutation::FlushAndFire => {
            if chaser > 0 && ranged > 0 {
                3.4 + (chaser + ranged).min(4) as f32 * 0.15
            } else {
                0.0
            }
        }
    }
}

/// Evaluate active squad permutations, cornering/escape pressure, combo windows, and visual link pairs.
pub fn evaluate_squad_tactics(
    enemies: &[Enemy],
    perception: &Perception,
    tactic_state: &mut SquadTacticState,
    room_radius: f32,
    map_type: &str,
    enemy_dt: f32,
) -> SquadContext {
    let dt = enemy_dt.max(0.0);
    tactic_state.hold_timer = (tactic_state.hold_timer - dt).max(0.0);
    tactic_state.flush_trigger_timer = (tactic_state.flush_trigger_timer - dt).max(0.0);
    tactic_state.active_charge_timer = (tactic_state.active_charge_timer - dt).max(0.0);

    let mut counts = [0usize; ROLE_SLOTS];
    let mut pressure_from_squad = Vec2::ZERO;
    let mut pressure_weight = 0.0_f32;
    let mut shooter_winding = false;
    let mut nearest_tank: Option<(f32, Vec2, u64)> = None;
    let mut vip: Option<(i32, f32, Vec2)> = None;

    for e in enemies
        .iter()
        .filter(|e| !e.is_dead && e.hp > 0 && !e.is_boss())
    {
        counts[e.role.index()] += 1;

        // Track squad pressure around player to compute the open escape corridor.
        let to_enemy = e.pos - perception.player_pos;
        let d = to_enemy.length();
        if d > 1e-3 && d < 280.0 {
            let role_w = match e.role {
                EnemyRole::Tank | EnemyRole::Charger => 1.6,
                EnemyRole::Chaser | EnemyRole::Swarm | EnemyRole::Flyer => 1.25,
                _ => 0.75,
            };
            let w = role_w * (1.0 - d / 280.0).clamp(0.15, 1.0);
            pressure_from_squad += (to_enemy / d) * w;
            pressure_weight += w;
        }

        if matches!(
            e.ai.sub_state,
            EnemySubState::RangedWindup
                | EnemySubState::SniperWindup
                | EnemySubState::SpitterWindup
        ) {
            shooter_winding = true;
        }

        if matches!(
            e.ai.sub_state,
            EnemySubState::BomberWindup | EnemySubState::ChargerWindup
        ) {
            let to_p = safe_dir(perception.player_pos - e.pos, Vec2::new(1.0, 0.0));
            let side_dot = perception.intent_vel.dot(perp(to_p));
            let esc = if side_dot.abs() > 15.0 {
                perp(to_p) * side_dot.signum()
            } else {
                perp(to_p) * if e.spawn_index % 2 == 0 { 1.0 } else { -1.0 }
            };
            tactic_state.flush_trigger_timer = 0.85;
            tactic_state.flush_escape_dir = safe_dir(esc, Vec2::new(0.0, 1.0));
        }

        if matches!(
            e.ai.sub_state,
            EnemySubState::ChargerWindup | EnemySubState::ChargerCharging
        ) && e.ai.charge_dir.length_squared() > 0.25
        {
            tactic_state.active_charge_origin = e.pos;
            tactic_state.active_charge_dir = e.ai.charge_dir.normalized();
            tactic_state.active_charge_timer = 0.85;
        }

        if e.role == EnemyRole::Tank {
            let td2 = (e.pos - perception.player_pos).length_squared();
            if nearest_tank.is_none_or(|(best, _, _)| td2 < best) {
                nearest_tank = Some((td2, e.pos, e.id));
            }
        }

        // Priority VIP for Warden escorts (Sniper > Bomber > Tank > Engineer > Spitter).
        let vip_rank = match e.role {
            EnemyRole::Sniper => 5,
            EnemyRole::Bomber => 4,
            EnemyRole::Tank => 3,
            EnemyRole::Engineer => 2,
            EnemyRole::Spitter => 1,
            _ => 0,
        };
        if vip_rank > 0 && !(e.is_elite && e.elite_affix == "warden") {
            if vip.is_none_or(|(br, bd, _)| vip_rank > br || (vip_rank == br && d < bd)) {
                vip = Some((vip_rank, d, e.pos));
            }
        }
    }

    // Add arena-wall cornering pressure when player is close to an edge.
    let edge_n = arena_edge_normal(perception.player_pos, room_radius, map_type);
    let clamped_probe = clamp_entity_to_map(
        perception.player_pos - edge_n * 135.0,
        room_radius,
        10.0,
        map_type,
    );
    let near_wall =
        (clamped_probe - (perception.player_pos - edge_n * 135.0)).length_squared() > 25.0;
    if near_wall && edge_n.length_squared() > 0.25 {
        // Wall blocks the outward direction (-edge_n), adding pressure from the wall side.
        pressure_from_squad += (-edge_n.normalized()) * 1.45;
        pressure_weight += 1.45;
    }

    let player_cornered = pressure_weight >= 0.85 && pressure_from_squad.length_squared() > 0.12;
    let player_escape_dir = if player_cornered {
        safe_dir(
            -pressure_from_squad,
            safe_dir(perception.intent_vel, Vec2::new(1.0, 0.0)),
        )
    } else if perception.intent_vel.length_squared() > 25.0 {
        perception.intent_vel.normalized()
    } else if perception.smoothed_vel.length_squared() > 25.0 {
        perception.smoothed_vel.normalized()
    } else {
        Vec2::new(1.0, 0.0)
    };

    // Refresh active permutations when hysteresis expires or a slot becomes ineligible.
    for slot in &mut tactic_state.active {
        if let Some(p) = *slot {
            if permutation_score(p, &counts) <= 0.0 {
                *slot = None;
            }
        }
    }
    if tactic_state.hold_timer <= 0.0 || tactic_state.active[0].is_none() {
        let mut ranked: Vec<(f32, usize, SquadPermutation)> = SquadPermutation::ALL
            .iter()
            .enumerate()
            .filter_map(|(ord, &p)| {
                let s = permutation_score(p, &counts);
                (s > 0.0).then_some((s, ord, p))
            })
            .collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let next0 = ranked.first().map(|x| x.2);
        let next1 = ranked.get(1).map(|x| x.2);
        if tactic_state.active != [next0, next1] {
            tactic_state.active = [next0, next1];
            tactic_state.hold_timer = 2.5;
        }
    }

    // Build up to 3 subtle visual link pairs for cooperating roles so players can read active combos.
    tactic_state.link_pairs.clear();
    for perm in tactic_state.active.into_iter().flatten() {
        let (roles_a, roles_b): (&[EnemyRole], &[EnemyRole]) = match perm {
            SquadPermutation::PhalanxScreen => {
                (&[EnemyRole::Tank], &[EnemyRole::Ranged, EnemyRole::Sniper])
            }
            SquadPermutation::FlushAndExecute => (
                &[EnemyRole::Bomber, EnemyRole::Charger],
                &[EnemyRole::Sniper],
            ),
            SquadPermutation::KillboxCrossfire => (&[EnemyRole::Ranged], &[EnemyRole::Spitter]),
            SquadPermutation::AnvilAndHammer => (
                &[EnemyRole::Chaser, EnemyRole::Charger],
                &[EnemyRole::Bomber],
            ),
            SquadPermutation::MinefieldFunnel => (
                &[EnemyRole::Engineer],
                &[EnemyRole::Charger, EnemyRole::Chaser],
            ),
            SquadPermutation::MobileBastion => (&[EnemyRole::Engineer], &[EnemyRole::Tank]),
            SquadPermutation::ZoneDenialGrid => (&[EnemyRole::Engineer], &[EnemyRole::Bomber]),
            SquadPermutation::BreachAndFlood => (&[EnemyRole::Tank], &[EnemyRole::Swarm]),
            SquadPermutation::ScissorsDive => (
                &[EnemyRole::Flyer],
                &[EnemyRole::Chaser, EnemyRole::Charger],
            ),
            SquadPermutation::PinAndPelt => {
                (&[EnemyRole::Swarm], &[EnemyRole::Ranged, EnemyRole::Sniper])
            }
            SquadPermutation::HighLowPinch => (
                &[EnemyRole::Flyer],
                &[EnemyRole::Spitter, EnemyRole::Sniper],
            ),
            SquadPermutation::FlushAndFire => (&[EnemyRole::Chaser], &[EnemyRole::Ranged]),
        };
        let a = enemies
            .iter()
            .filter(|e| !e.is_dead && e.hp > 0 && roles_a.contains(&e.role))
            .min_by_key(|e| e.spawn_index);
        let b = enemies
            .iter()
            .filter(|e| !e.is_dead && e.hp > 0 && roles_b.contains(&e.role))
            .min_by_key(|e| e.spawn_index);
        if let (Some(ea), Some(eb)) = (a, b) {
            if (ea.pos - eb.pos).length_squared() <= 460.0_f32.powi(2) {
                tactic_state.link_pairs.push((ea.id, eb.id, perm.color()));
            }
        }
    }

    SquadContext {
        active: tactic_state.active,
        player_escape_dir,
        player_cornered,
        flush_window_active: tactic_state.flush_trigger_timer > 0.0,
        flush_escape_dir: tactic_state.flush_escape_dir,
        active_charge_origin: tactic_state.active_charge_origin,
        active_charge_dir: tactic_state.active_charge_dir,
        active_charge_active: tactic_state.active_charge_timer > 0.0,
        shooter_winding,
        tank_anchor_pos: nearest_tank.map(|(_, p, _)| p),
        priority_vip_pos: vip.map(|(_, _, p)| p),
    }
}

/// Choose the Bomber's drop target from 3 deterministic candidates, prioritizing
/// the player's squad-cornered escape pocket so standing still OR backing out gets punished.
pub fn choose_bomber_corner_drop(
    base_predicted: Vec2,
    perception: &Perception,
    squad: &SquadContext,
    fuse_seconds: f32,
    room_radius: f32,
    map_type: &str,
    enemy_seed: f32,
) -> Vec2 {
    let intent_dir = if perception.intent_vel.length_squared() > 25.0 {
        perception.intent_vel.normalized()
    } else if perception.smoothed_vel.length_squared() > 25.0 {
        perception.smoothed_vel.normalized()
    } else {
        squad.player_escape_dir
    };
    let normal_sign = if (enemy_seed * 100.0) as i32 % 2 == 0 {
        1.0
    } else {
        -1.0
    };
    let post_fuse_est = clamp_entity_to_map(
        perception.player_pos + perception.intent_vel * (fuse_seconds * 0.65),
        room_radius,
        24.0,
        map_type,
    );

    let c0 = clamp_entity_to_map(base_predicted, room_radius, 24.0, map_type);
    let c1 = clamp_entity_to_map(
        base_predicted + squad.player_escape_dir * 68.0,
        room_radius,
        24.0,
        map_type,
    );
    let c2 = clamp_entity_to_map(
        base_predicted + perp(intent_dir) * (normal_sign * 62.0),
        room_radius,
        24.0,
        map_type,
    );

    // When squadmates or walls are cornering the player (or AnvilAndHammer / ZoneDenialGrid is active),
    // bias strongly toward the open escape pocket to force an immediate positional rotation.
    if squad.player_cornered
        || squad.has(SquadPermutation::AnvilAndHammer)
        || squad.has(SquadPermutation::ZoneDenialGrid)
    {
        if (c1 - base_predicted).length_squared() > 20.0_f32.powi(2) {
            return c1;
        }
    }

    let candidates = [c0, c1, c2];
    let mut best = c0;
    let mut best_d2 = (c0 - post_fuse_est).length_squared();
    for cand in candidates.into_iter().skip(1) {
        let d2 = (cand - post_fuse_est).length_squared();
        if d2 < best_d2 {
            best_d2 = d2;
            best = cand;
        }
    }
    best
}

/// Prefer arena chokepoints (Cross arm junctions, Donut narrowings, or Charger lane flanks)
/// for Engineer mine placement.
pub fn choose_engineer_tactic_mine_spot(
    base_predicted: Vec2,
    squad: &SquadContext,
    room_radius: f32,
    map_type: &str,
    enemy_seed: f32,
) -> Vec2 {
    if squad.has(SquadPermutation::MinefieldFunnel) && squad.active_charge_active {
        let side = if (enemy_seed * 100.0) as i32 % 2 == 0 {
            1.0
        } else {
            -1.0
        };
        let flank_spot = squad.active_charge_origin
            + squad.active_charge_dir * 135.0
            + perp(squad.active_charge_dir) * (side * 86.0);
        return clamp_entity_to_map(flank_spot, room_radius, 34.0, map_type);
    }

    if map_type == MAP_CROSS {
        let hub = room_radius * crate::sim::config::CROSS_ARM_RATIO * 0.78;
        let junctions = [
            Vec2::new(hub, hub),
            Vec2::new(-hub, hub),
            Vec2::new(hub, -hub),
            Vec2::new(-hub, -hub),
        ];
        if let Some(&nearest) = junctions.iter().min_by(|a, b| {
            (**a - base_predicted)
                .length_squared()
                .total_cmp(&(**b - base_predicted).length_squared())
        }) {
            if (nearest - base_predicted).length() < 150.0 {
                return clamp_entity_to_map(
                    base_predicted * 0.45 + nearest * 0.55,
                    room_radius,
                    34.0,
                    map_type,
                );
            }
        }
    }

    base_predicted
}
