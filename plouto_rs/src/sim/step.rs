use std::f32::consts::{PI, TAU};

use crate::sim::ai_skill::ai_skill;
use crate::sim::behaviors::{
    append_trap_capped, cancel_attack_for_interrupt, commit_granted_attacks, remove_telegraph,
    steer_clear_of_obstacles, update_regular_behavior, BehaviorContext, TELEGRAPH_OWNER,
};
use crate::sim::bosses::update_boss_enemy;
use crate::sim::config::{
    elite_affix_color, enemy_color, powerup_color, BOOST_DAMAGE_REDUCTION,
    BOOST_RAM_COOLDOWN_SECONDS, BOOST_RAM_DAMAGE, BOOST_SPEED_MULT, CHAIN_ARC_COLOR,
    CHAIN_HOPS_PER_STEP_MAX, ELITE_MENDER_COLOR, ELITE_REFLECT_COOLDOWN, ELITE_REFLECT_SPEED,
    ELITE_SPLIT_COUNT, ELITE_SPLIT_HP_FRAC, ELITE_VOLATILE_BLAST_DAMAGE,
    ELITE_VOLATILE_BLAST_RADIUS, ELITE_VOLATILE_COLOR, ENEMY_CONTACT_DAMAGE,
    EVENT_METEOR_DODGE_WINDOW, EVENT_METEOR_RADIUS, EVENT_METEOR_WARN, FANFARE_MIN_GAP,
    PLAYER_HIT_GRACE_SECONDS, SHAKE_CRIT_IMPULSE, SHAKE_DECAY, SHAKE_HIT_CEILING,
    SHAKE_HIT_FRAME_MAX, SHAKE_HIT_IMPULSE, SHAKE_PLAYER_HIT_BASE, SHAKE_PLAYER_HIT_MAX,
    SHAKE_PLAYER_HIT_PER_HP, TANK_DEATH_BLAST_DAMAGE, TANK_DEATH_BLAST_RADIUS, ULTRA_BEAM_COLOR,
    ULTRA_BEAM_THICKNESS, ULTRA_BEAM_TTL, ULTRA_BLAST_RADIUS, ULTRA_BOSS_TIER1_FRAC, ULTRA_CAPACITOR_COST, ULTRA_CHARGE_BOSS, ULTRA_CHARGE_ELITE, ULTRA_CHARGE_KILL, ULTRA_CHARGE_LOOT_DRONE, ULTRA_CHARGE_MAXED_LEVEL, ULTRA_CHARGE_MULT_CAP, ULTRA_CHARGE_RING, ULTRA_CHARGE_SWARM,
    ULTRA_BOSS_TIER3_FRAC, ULTRA_BOSS_TIER4_FRAC, ULTRA_COOLDOWN, ULTRA_DAMAGE_BASE,
    ULTRA_DAMAGE_MULT, ULTRA_HOLD_SECONDS, ULTRA_WAVE_HALF_WIDTH, ULTRA_WAVE_SPEED, ULTRA_WAVE_TTL,
};
use crate::sim::config::{
    ECHO_COLOR, ECHO_RING_RADIUS, ECHO_RING_SECONDS, ELITE_MENDER_HEAL, ELITE_MENDER_INTERVAL,
    ELITE_MENDER_RADIUS, MAGNET_RADIUS_NORMAL, MAGNET_RADIUS_SPECIAL, PICKUP_PULL_BASE_SPEED,
    PICKUP_PULL_NEARBY_GAIN, PICKUP_RADIUS_NORMAL, PICKUP_RADIUS_SPECIAL,
};
use crate::sim::director::AttackDirector;
use crate::sim::bulwark;
use crate::sim::threats;
use crate::sim::drone::update_drone;
use crate::sim::victory;
use crate::sim::enemy::{assign_run_keys, boss_title, swarm_formation_key, Enemy, EnemySubState};
use crate::sim::events::{begin_wave_event, build_wave_event, end_wave_event, update_arena_event, ArenaEvent};
use crate::sim::hazards::{LaserBeam, PendingSplit, Trap, UltraWave};
use crate::sim::layout::resolve_circle_obstacles;
use crate::sim::level::{
    enemy_stats, maybe_spawn_wave_powerup, spawn_loot_on_enemy_death, spawn_wave_after,
};
use crate::sim::locomotion::{self, MoveIntent};
use crate::sim::math::{
    clamp_entity_to_map, dist, dist_sq, mortar_landing_target, point_segment_distance_sq,
    segment_circle_first_hit_t, Vec2,
};
use crate::sim::items::{Stat, Tag};
use crate::sim::mutations::{enemy_xp_value, roll_mutation_offer, TWIN_DAMAGE};
use crate::sim::mutators::{shape_enemy_volley, steer_velocity, tick_shield_regen};
use crate::sim::objectives::{
    diamond_ricochet_bonus, spawn_wave_objective, step_objective, ArenaObjective,
    ObjectiveStepOutcome, CAPTURE_RING_XP, DIAMOND_BOUNCE_DAMAGE_MULT, DONUT_PULSE_INTERVAL,
    DONUT_PULSE_WARN, LOOT_DRONE_XP,
};
use crate::sim::perception::build_perception;
use crate::sim::player::{
    compute_dash_cd, perform_dash, recharge_dash, shorten_dash_cooldown, update_boost,
};
use crate::sim::power::{
    ARC_SHARE, BLADE_SECONDS, DETONATOR_HULL, DETONATOR_SECONDS, PHASE_MISSILE_SECONDS,
    PULSE_NOVA_SECONDS, ULTRA_SECONDS, WINGMAN_SECONDS,
    execute_bonus, scavenger_drop_mult, scavenger_time_mult, soften_boss_hit,
    CHILL_BOSS_BONUS, CHILL_SECONDS, CHILL_SLOW, CORE_BARRIER, CORE_HULL, LEVEL_DAMAGE, LEVEL_HULL,
};
use crate::sim::powerup::{
    apply_powerup, enemy_time_scale, expire_timed_effects, expire_weapon_pickup, is_rare_powerup,
    pickup_magnet_mods, tick_powerups, timed_active, PickupSound,
};
use crate::sim::projectile::{spawn_player_projectiles, Projectile};
use crate::sim::rpg::{
    advance_temp_rewards, apply_perm_reward, apply_temp_reward, has_relic, recompute_temp_mods,
    roll_boss_rewards,
};
use crate::sim::specials::{
    apply_repulsor_shockwave, can_split_crit, chain_arc_damage, find_chain_target,
    spawn_echo_projectile, steer_homing_projectiles, step_ricochet_bounce_with_limit, EchoRing,
    RicochetStep,
};
use crate::sim::state::{
    BossRewardOffer, DamageRejection, DamageResult, DamageTarget, PendingPlayerDamage,
    PendingReflect, SimEvent, SimInput, SimState,
};
use crate::sim::squads::plan_posts;
use crate::sim::tactics::evaluate_squad_tactics;
use crate::sim::weapons::{
    get_effective_fire_rate, get_weapon_color, shot_sfx_for_weapon, weapon_min_cooldown,
};

pub const WAVE_COOLDOWN_S: f32 = crate::sim::config::WAVE_COOLDOWN;

const DASH_BUFFER_SECONDS: f32 = 0.10;

fn trigger_dash(state: &mut SimState, direction: Vec2, events: &mut Vec<SimEvent>) {
    let position = state.player.pos;
    let dash_cd_mult = state.effective_dash_cd_mult();
    if perform_dash(
        &mut state.player,
        state.time,
        state.dash_cd_difficulty,
        dash_cd_mult,
        direction,
        position,
    ) {
        if has_relic(&state.run_permanent_rewards, "relic_vector_jets") {
            state.player.boost_energy =
                (state.player.boost_energy + 16.0).min(state.player.boost_max_energy);
        }
        trigger_dash_missiles(state, events);
        crate::sim::items::on_dash(state);
        state.focus.armed = true;
        crate::sim::evolution::on_dash(state, events);
        crate::sim::families::on_dash(state);
        crate::sim::ships::on_dash(state, events);
        state.run_stats.on_dash();
        events.push(SimEvent::Audio {
            clip: "dash",
            volume: 0.7,
            pitch_jitter: 0.05,
            min_gap: 0.0,
        });
        events.push(SimEvent::DashEffect {
            pos: state.player.pos,
            dir: state.player.dash_direction,
            color: state
                .run_skin
                .dash_color()
                .unwrap_or_else(|| state.run_skin.ship_palette().trail),
        });
        events.push(SimEvent::ScreenFlashDash(0.7));
    }
}

fn restore_reward_shield(state: &mut SimState, amount: i32, events: &mut Vec<SimEvent>) {
    let restored = (crate::sim::config::SHIELD_MAX - state.player.shield).clamp(0, amount);
    if restored > 0 {
        state.player.shield += restored;
        events.push(SimEvent::Popup {
            pos: state.player.pos,
            text: format!("+{restored} SHIELD"),
            color: [115, 235, 250],
            big: false,
        });
        events.push(SimEvent::PickupCollection {
            pos: state.player.pos,
            color: [115, 235, 250],
        });
    }
}

fn trigger_static_wake(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if !state.temp_mods.dash_screen {
        return;
    }
    let pos = state.player.pos;
    const RADIUS: f32 = 92.0;
    state.projectiles.retain(|projectile| {
        projectile.owner != "enemy" || dist_sq(projectile.pos, pos) > RADIUS * RADIUS
    });
    events.push(SimEvent::Shockwave {
        pos,
        color: [112, 230, 255],
        max_radius: RADIUS,
        ttl: 0.24,
    });
}

fn trigger_phase_shard(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if !has_relic(&state.run_permanent_rewards, "relic_phase_shard") {
        return;
    }

    let origin = state.player.pos;
    let radius = 78.0;
    let radius_sq = radius * radius;
    let hit_ids: Vec<u64> = state
        .enemies
        .iter()
        .filter(|enemy| !enemy.is_dead && enemy.hp > 0 && dist_sq(enemy.pos, origin) <= radius_sq)
        .map(|enemy| enemy.id)
        .collect();
    let damage = state.effect_damage(Tag::Swift, 0.18).max(5);

    for enemy_id in hit_ids {
        let Some(idx) = state
            .enemies
            .iter()
            .position(|enemy| enemy.id == enemy_id && !enemy.is_dead && enemy.hp > 0)
        else {
            continue;
        };
        let hit_pos = state.enemies[idx].pos;
        damage_enemy_idx(state, idx, damage, false, "phase shard", events);
        events.push(SimEvent::HitParticles {
            pos: hit_pos,
            color: [196, 132, 255],
        });
        if state.enemies.get(idx).is_some_and(|enemy| enemy.hp <= 0) {
            kill_enemy_by_id(state, enemy_id, true, true, events);
        }
    }

    events.push(SimEvent::Shockwave {
        pos: origin,
        color: [184, 112, 255],
        max_radius: radius,
        ttl: 0.30,
    });
}

fn damage_player(state: &mut SimState, amount: i32, source: &'static str, grace_seconds: f32) {
    state.pending_player_damage.push(PendingPlayerDamage {
        source,
        raw_damage: amount,
        grace_seconds: grace_seconds.max(PLAYER_HIT_GRACE_SECONDS),
    });
}

fn resolve_player_damage(
    state: &mut SimState,
    candidate: PendingPlayerDamage,
    events: &mut Vec<SimEvent>,
) -> DamageResult {
    let mut result = DamageResult {
        source: candidate.source,
        target: DamageTarget::Player,
        raw_damage: candidate.raw_damage,
        adjusted_damage: 0,
        shield_damage: 0,
        health_damage: 0,
        rejected: None,
        killed: false,
    };
    if candidate.raw_damage <= 0 {
        result.rejected = Some(DamageRejection::NonPositive);
        events.push(SimEvent::DamageResolved(result));
        return result;
    }
    if state.player.invincibility_timer > 0.0 || state.time < state.player.aegis_until {
        result.rejected = Some(DamageRejection::Invulnerable);
        events.push(SimEvent::DamageResolved(result));
        return result;
    }

    if std::mem::take(&mut state.items.block_ready) {
        result.rejected = Some(DamageRejection::Invulnerable);
        state.player.invincibility_timer = candidate.grace_seconds.max(0.5);
        events.push(SimEvent::Popup {
            pos: state.player.pos,
            text: "BLOCKED".to_string(),
            color: [160, 210, 130],
            big: true,
        });
        events.push(SimEvent::DamageResolved(result));
        return result;
    }

    let mut amount = candidate.raw_damage;
    if state.player.is_boosting {
        amount = (((amount as f32) * (1.0 - BOOST_DAMAGE_REDUCTION)).round() as i32).max(1);
    }
    let mut mult = state.incoming_damage_mult
        * state.temp_mods.incoming_damage
        * crate::sim::power::wave_threat_mult(state.wave)
        * state.items.stats.value(Stat::Armour)
        * victory::current_mult(state).damage;
    if matches!(
        candidate.source,
        "enemy contact" | "boss contact" | "boost ram contact"
    ) && has_relic(&state.run_permanent_rewards, "relic_counterweight")
    {
        mult *= 0.75;
    }
    if (mult - 1.0).abs() > 1e-6 {
        amount = (((amount as f32) * mult).round() as i32).max(1);
    }
    result.adjusted_damage = amount;
    state.player.last_hurt = state.time;

    if state.player.shield > 0 {
        result.shield_damage = state.player.shield.min(amount);
        state.player.shield -= result.shield_damage;
        amount -= result.shield_damage;
        if result.shield_damage > 0 {
            events.push(SimEvent::ShieldHit {
                pos: state.player.pos,
                absorbed: result.shield_damage,
            });
            events.push(SimEvent::Audio {
                clip: "shield_hit",
                volume: 0.6,
                pitch_jitter: 0.05,
                min_gap: 0.05,
            });
        }
    }

    state.player.invincibility_timer = state
        .player
        .invincibility_timer
        .max(candidate.grace_seconds);
    if result.shield_damage > 0
        && state.player.shield == 0
        && has_relic(&state.run_permanent_rewards, "relic_impact_loom")
    {
        state.player.invincibility_timer = state.player.invincibility_timer.max(0.65);
    }

    result.health_damage = amount.max(0);
    // Achievement tracking: only health loss counts as a hit. A shield-only block keeps the
    // Untouchable / Flawless streak and is tracked separately.
    if result.health_damage > 0 {
        state.run_stats.on_player_hit(result.health_damage);
    } else if result.shield_damage > 0 {
        state.run_stats.on_shield_block();
    }
    if result.health_damage > 0 {
        state.player.hp -= result.health_damage;
        state.player.damage_flash_timer = 0.12;
        events.push(SimEvent::Audio {
            clip: "hurt",
            volume: 0.9,
            pitch_jitter: 0.04,
            min_gap: 0.08,
        });
        events.push(SimEvent::Popup {
            pos: state.player.pos,
            text: format!("-{}", result.health_damage),
            color: [255, 110, 110],
            big: result.health_damage >= 20,
        });
        if result.health_damage >= 25 {
            state.hitstop = state.hitstop.max(0.05);
        }
        events.push(SimEvent::ScreenFlashHit(
            (0.28 + (result.health_damage as f32) * 0.03).min(1.0),
        ));
        let hp_shake = (SHAKE_PLAYER_HIT_BASE
            + (result.health_damage as f32) * SHAKE_PLAYER_HIT_PER_HP)
            .clamp(SHAKE_PLAYER_HIT_BASE, SHAKE_PLAYER_HIT_MAX);
        state.add_shake(hp_shake, None);
        state.score.on_player_hit();
    }
    // Hangar Second Wind.
    if state.player.hp <= 0 && !state.revived && state.meta.revives() {
        state.revived = true;
        state.player.hp = (state.player.max_hp * 3 / 10).max(1);
        state.player.invincibility_timer = 2.0;
        events.push(SimEvent::Popup {
            pos: state.player.pos,
            text: "SECOND WIND".to_string(),
            color: [125, 240, 165],
            big: true,
        });
    }
    result.killed = state.player.hp <= 0;
    events.push(SimEvent::DamageResolved(result));
    result
}

fn resolve_pending_player_damage(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if state.pending_player_damage.is_empty() {
        return;
    }
    let mut candidates = std::mem::take(&mut state.pending_player_damage);
    candidates.sort_by(|a, b| {
        a.raw_damage
            .cmp(&b.raw_damage)
            .then_with(|| a.grace_seconds.total_cmp(&b.grace_seconds))
            .then_with(|| a.source.cmp(b.source))
    });
    if state.player.invincibility_timer > 0.0 {
        for candidate in candidates.drain(..) {
            resolve_player_damage(state, candidate, events);
        }
    } else if let Some(candidate) = candidates.pop() {
        for superseded in candidates.drain(..) {
            events.push(SimEvent::DamageResolved(DamageResult {
                source: superseded.source,
                target: DamageTarget::Player,
                raw_damage: superseded.raw_damage,
                adjusted_damage: 0,
                shield_damage: 0,
                health_damage: 0,
                rejected: Some(DamageRejection::SupersededByStrongerSameStepHit),
                killed: false,
            }));
        }
        resolve_player_damage(state, candidate, events);
    }
    state.pending_player_damage = candidates;
}

pub(crate) fn damage_enemy_idx(
    state: &mut SimState,
    idx: usize,
    mut amount: i32,
    is_crit: bool,
    source: &'static str,
    events: &mut Vec<SimEvent>,
) -> DamageResult {
    if idx >= state.enemies.len() {
        let result = DamageResult {
            source,
            target: DamageTarget::Unknown,
            raw_damage: amount,
            adjusted_damage: 0,
            shield_damage: 0,
            health_damage: 0,
            rejected: Some(DamageRejection::MissingTarget),
            killed: false,
        };
        events.push(SimEvent::DamageResolved(result));
        return result;
    }
    let target_id = state.enemies[idx].id;
    if amount <= 0 {
        let result = DamageResult {
            source,
            target: DamageTarget::Enemy(target_id),
            raw_damage: amount,
            adjusted_damage: 0,
            shield_damage: 0,
            health_damage: 0,
            rejected: Some(DamageRejection::NonPositive),
            killed: state.enemies[idx].hp <= 0,
        };
        events.push(SimEvent::DamageResolved(result));
        return result;
    }
    if state.enemies[idx].is_buried() {
        let result = DamageResult {
            source,
            target: DamageTarget::Enemy(target_id),
            raw_damage: amount,
            adjusted_damage: 0,
            shield_damage: 0,
            health_damage: 0,
            rejected: Some(DamageRejection::MissingTarget),
            killed: false,
        };
        events.push(SimEvent::DamageResolved(result));
        return result;
    }
    let pos = state.enemies[idx].pos;
    let raw_damage = amount;
    let direct_gun_hit = matches!(
        source,
        "player weapon projectile"
            | "heavy cannon direct hit"
            | "siege mortar direct hit"
            | "flak shell direct hit"
    );
    if direct_gun_hit {
        let target = &state.enemies[idx];
        let finisher = !target.is_boss()
            && target.hp <= target.max_hp / 4
            && has_relic(&state.run_permanent_rewards, "relic_deadeye");
        let distant = dist_sq(pos, state.player.pos) >= 240.0 * 240.0
            && has_relic(&state.run_permanent_rewards, "relic_rangefinder");
        if finisher || distant {
            // Add the two situational bonuses when they overlap.
            let bonus = 1.0 + if finisher { 0.20 } else { 0.0 } + if distant { 0.15 } else { 0.0 };
            amount = (amount as f32 * bonus).round() as i32;
        }
    }
    let bypass_armor = source == "ultra" || (direct_gun_hit && state.temp_mods.breach_rounds);
    if !bypass_armor && state.enemies[idx].behavior == "tank" && state.enemies[idx].ai.push_t > 0.0
    {
        amount = ((amount as f32) * 0.65).round().max(1.0) as i32;
        events.push(SimEvent::HitParticles {
            pos,
            color: [255, 185, 90],
        });
    }
    let guarded = !bypass_armor
        && !state.enemies[idx].is_boss()
        && state.enemies.iter().any(|ward| {
            ward.id != target_id
                && !ward.is_dead
                && ward.hp > 0
                && ward.is_elite
                && ward.elite_affix == "warden"
                && dist_sq(ward.pos, pos) <= crate::sim::config::ELITE_WARD_RADIUS.powi(2)
        });
    if guarded {
        let protected_amount = ((amount as f32) * crate::sim::config::ELITE_WARD_DAMAGE_MULT)
            .round()
            .max(1.0) as i32;
        let absorbed = amount - protected_amount;
        amount = protected_amount;
        if absorbed > 0 {
            events.push(SimEvent::WardAbsorb { pos });
        }
    }
    if source != "ultra" {
        let mut bonus = 1.0 + execute_bonus(&state.mutations, &state.enemies[idx]);
        if state.enemies[idx].is_boss() && state.enemies[idx].is_chilled(state.time) {
            bonus += CHILL_BOSS_BONUS[state.mutations.stacks_of("cryo_rounds").min(3) as usize];
        }
        if state.enemies[idx].is_boss() {
            bonus += state.items.stats.value(Stat::BossDamage) - 1.0;
        } else if state.enemies[idx].is_elite {
            bonus += state.items.stats.value(Stat::EliteDamage) - 1.0;
        }
        amount = (amount as f32 * bonus).round() as i32;
        if state.enemies[idx].is_boss() {
            amount = soften_boss_hit(&mut state.enemies[idx], amount);
        }
    }
    if state.enemies[idx].ai.break_gauge.is_broken(state.time) && source != "ultra" {
        amount = ((amount as f32) * crate::sim::stagger::BREAK_DAMAGE_MULT).round() as i32;
    }
    state.enemies[idx].hit_flash_timer = 0.12;
    state.enemies[idx].ai.shield_regen_idle = 0.0;
    state.enemies[idx].ai.shield_channel_left = 0.0;
    events.push(SimEvent::Audio {
        clip: if is_crit { "hit_crit" } else { "hit" },
        volume: 0.5,
        pitch_jitter: 0.06,
        min_gap: 0.02,
    });
    if is_crit {
        events.push(SimEvent::Popup {
            pos,
            text: format!("{amount}!"),
            color: [255, 225, 75],
            big: true,
        });
        events.push(SimEvent::CritSpark(pos));
    } else {
        events.push(SimEvent::Popup {
            pos,
            text: amount.to_string(),
            color: [255, 255, 255],
            big: false,
        });
    }
    let adjusted_damage = amount;
    let shield_damage = if state.enemies[idx].shield > 0 {
        let absorbed = state.enemies[idx].shield.min(amount);
        state.enemies[idx].shield -= absorbed;
        amount -= absorbed;
        if absorbed > 0 {
            events.push(SimEvent::ShieldHit { pos, absorbed });
        }
        absorbed
    } else {
        0
    };
    if amount > 0 {
        state.enemies[idx].hp -= amount;
        let now = state.time;
        if crate::sim::stagger::add_break_damage(
            &mut state.enemies[idx],
            amount,
            source == "ultra",
            now,
        ) {
            break_boss(state, idx, events);
        }
    }
    let result = DamageResult {
        source,
        target: DamageTarget::Enemy(target_id),
        raw_damage,
        adjusted_damage,
        shield_damage,
        health_damage: amount.max(0),
        rejected: None,
        killed: state.enemies[idx].hp <= 0,
    };
    events.push(SimEvent::DamageResolved(result));
    result
}

/// Temporary owner that marks the shot being resolved while other code may edit the list.
const ACTIVE_PLAYER_SHOT: &str = "__active_player__";

/// Finds the marked shot again and returns it to the player.
fn reclaim_active_shot(state: &mut SimState) -> Option<usize> {
    let i = state
        .projectiles
        .iter()
        .position(|p| p.owner == ACTIVE_PLAYER_SHOT)?;
    state.projectiles[i].owner = "player".to_string();
    Some(i)
}

/// Cancels everything the boss is doing and leaves it open for `BREAK_SECONDS`.
fn break_boss(state: &mut SimState, idx: usize, events: &mut Vec<SimEvent>) {
    let boss = &mut state.enemies[idx];
    let (id, pos, color) = (boss.id, boss.pos, enemy_color(&boss.behavior, false));
    boss.stun_until = boss.stun_until.max(boss.ai.break_gauge.broken_until);
    boss.ai.signature = None;
    boss.vel = Vec2::ZERO;
    cancel_attack_for_interrupt(boss, &mut state.lasers, 0.8);
    state.arena_cages.retain(|c| c.owner_id != id);
    state.boss_meteors.retain(|m| m.owner_id != id);
    state.shock_rings.retain(|r| r.owner_id != id);
    state
        .phalanx_spears
        .retain(|s| s.owner_id != id || s.launched);
    state.gravity_fields.retain(|g| g.owner_id != id);
    state.hitstop = state.hitstop.max(0.10);
    state.add_shake(12.0, None);
    events.push(SimEvent::BossBroken { pos, color });
    events.push(SimEvent::AudioCue("boss_break"));
    events.push(SimEvent::Popup {
        pos: pos + Vec2::new(0.0, -40.0),
        text: "BREAK!".to_string(),
        color: [255, 235, 130],
        big: true,
    });
}

/// Earliest contact along this projectile's actual per-step path. A ricochet
/// path contains its incoming leg first and reflected leg second.
fn projectile_circle_impact(
    projectile: &Projectile,
    center: Vec2,
    radius: f32,
) -> Option<(usize, f32, Vec2)> {
    let end = projectile.pos;
    if let Some((start, bounce)) = projectile.pre_bounce_segment {
        if let Some(t) = segment_circle_first_hit_t(start, bounce, center, radius) {
            return Some((0, t, start + (bounce - start) * t));
        }
        let outgoing_start = projectile.prev_pos.unwrap_or(bounce);
        if let Some(t) = segment_circle_first_hit_t(outgoing_start, end, center, radius) {
            return Some((1, t, outgoing_start + (end - outgoing_start) * t));
        }
        None
    } else {
        let start = projectile.prev_pos.unwrap_or(end);
        segment_circle_first_hit_t(start, end, center, radius)
            .map(|t| (0, t, start + (end - start) * t))
    }
}

fn impact_obstacle_idx(
    state: &mut SimState,
    idx: usize,
    damage: i32,
    events: &mut Vec<SimEvent>,
) -> bool {
    if idx >= state.obstacles.len() {
        return false;
    }
    let pos = state.obstacles[idx].pos;
    let mut impact_color = [160, 160, 170];
    let mut breaks_crate = false;
    if state.runtime.enable_destructible_crates && damage > 0 && state.obstacles[idx].hp > 0 {
        let obstacle = &mut state.obstacles[idx];
        obstacle.hp = (obstacle.hp - damage).max(0);
        breaks_crate = obstacle.hp == 0;
        impact_color = if breaks_crate {
            [255, 204, 145]
        } else {
            [205, 168, 126]
        };
    }

    events.push(SimEvent::HitParticles {
        pos,
        color: impact_color,
    });
    if breaks_crate {
        state.obstacles.swap_remove(idx);
        events.push(SimEvent::DeathExplosion {
            pos,
            color: [190, 150, 105],
            behavior: "crate".to_string(),
        });
        events.push(SimEvent::Audio {
            clip: "explode",
            volume: 0.35,
            pitch_jitter: 0.08,
            min_gap: 0.08,
        });
        state.add_shake(2.5, None);
    }
    breaks_crate
}

fn dodge_imminent_meteor_zones(state: &mut SimState, dt: f32) {
    if dt <= 0.0 {
        return;
    }
    let warnings: Vec<(Vec2, f32)> = match state.arena_event.as_ref() {
        Some(ArenaEvent::MeteorShower(shower)) => shower
            .zones
            .iter()
            .filter_map(|zone| {
                let until_impact = zone.delay + EVENT_METEOR_WARN - shower.elapsed;
                (!zone.hit_done && until_impact > 0.0 && until_impact <= EVENT_METEOR_DODGE_WINDOW)
                    .then_some((zone.pos, until_impact))
            })
            .collect(),
        _ => return,
    };
    if warnings.is_empty() {
        return;
    }

    let obstacles = if state.runtime.enable_obstacles {
        state.obstacles.as_slice()
    } else {
        &[]
    };
    for enemy in &mut state.enemies {
        if enemy.is_boss()
            || enemy.is_dead
            || enemy.hp <= 0
            || enemy.is_stunned(state.time)
            || !matches!(
                enemy.behavior.as_str(),
                "ranged" | "sniper" | "spitter" | "flyer" | "engineer" | "bomber"
            )
        {
            continue;
        }

        let mut escape = Vec2::ZERO;
        let mut strongest = 0.0_f32;
        let mut strongest_dir = Vec2::ZERO;
        let mut urgency = 0.0_f32;
        let safe_radius = EVENT_METEOR_RADIUS + enemy.radius + 22.0;
        for &(zone_pos, until_impact) in &warnings {
            let delta = enemy.pos - zone_pos;
            let distance = delta.length();
            if distance >= safe_radius {
                continue;
            }
            let time_pressure = (1.0 - until_impact / EVENT_METEOR_DODGE_WINDOW).clamp(0.0, 1.0);
            let proximity = (1.0 - distance / safe_radius).clamp(0.0, 1.0);
            let influence = time_pressure * proximity;
            if influence <= 0.0 {
                continue;
            }
            let direction = if distance > 1.0e-5 {
                delta / distance
            } else {
                let angle = enemy.seed + enemy.id as f32 * 0.618_034;
                Vec2::new(angle.cos(), angle.sin())
            };
            escape += direction * influence;
            if influence > strongest {
                strongest = influence;
                strongest_dir = direction;
            }
            urgency = urgency.max(time_pressure);
        }

        if escape.length_squared() < 1.0e-5 {
            escape = strongest_dir;
        }
        if escape.length_squared() < 1.0e-5 {
            continue;
        }
        let move_dir = steer_clear_of_obstacles(enemy, escape.normalized(), obstacles);
        let speed_factor = 0.35 + 0.35 * urgency;
        // Do not write pos here: locomotion already integrated this tick, and a direct
        // displacement would snap ranged-type enemies. Instead slew vel toward the escape
        // velocity by at most accel * dt, so the next integration moves the enemy with it.
        let desired_vel = move_dir * (enemy.speed * speed_factor);
        // Same 18x-speed-per-second rate as the committed-move accel floor in locomotion.rs.
        // Reaches full escape speed in a few ticks, close to the old one-tick snap, without
        // the snap itself.
        let max_dv = enemy.speed * 18.0 * dt;
        let delta_v = desired_vel - enemy.vel;
        let dv_len = delta_v.length();
        enemy.vel = if dv_len <= max_dv || dv_len <= 1.0e-6 {
            desired_vel
        } else {
            enemy.vel + delta_v * (max_dv / dv_len)
        };
    }
}

fn reflect_back(
    state: &mut SimState,
    enemy_id: u64,
    damage: i32,
    events: &mut Vec<SimEvent>,
) -> bool {
    let Some(idx) = state.enemies.iter().position(|e| e.id == enemy_id) else {
        return false;
    };
    if state.enemies[idx].elite_affix != "reflector" || state.enemies[idx].ai.reflect_cd_left > 0.0
    {
        return false;
    }
    state.enemies[idx].ai.reflect_cd_left = ELITE_REFLECT_COOLDOWN;
    let epos = state.enemies[idx].pos;
    let to_player = state.player.pos - epos;
    let dir = if to_player.length_squared() > 1e-12 {
        to_player.normalized()
    } else {
        Vec2::new(1.0, 0.0)
    };
    let reflected_dmg = damage.clamp(6, 18 + state.wave / 2);
    let end = epos + dir * (ELITE_REFLECT_SPEED * 2.0);
    let bid = state.alloc_id();
    state.lasers.push(
        LaserBeam::new(
            epos,
            end,
            0,
            4.5,
            0.0,
            0.16,
            [255, 220, 120],
            TELEGRAPH_OWNER,
        )
        .with_id(bid),
    );
    state.pending_reflects.push(PendingReflect {
        pos: epos,
        dir,
        damage: reflected_dmg,
        delay_left: 0.16,
    });
    events.push(SimEvent::Shockwave {
        pos: epos,
        color: [255, 220, 120],
        max_radius: 34.0,
        ttl: 0.25,
    });
    events.push(SimEvent::AudioCue("reflect"));
    true
}

pub(crate) fn kill_enemy_by_id(
    state: &mut SimState,
    enemy_id: u64,
    death_particles: bool,
    player_chain: bool,
    events: &mut Vec<SimEvent>,
) {
    kill_enemy_inner(state, enemy_id, death_particles, player_chain, true, events);
}

/// Removes an enemy that destroyed itself on the player (contact suicide). Scores as usual,
/// but is not credited to the player's achievement stats (`RunStats`).
fn kill_enemy_uncredited(
    state: &mut SimState,
    enemy_id: u64,
    death_particles: bool,
    player_chain: bool,
    events: &mut Vec<SimEvent>,
) {
    kill_enemy_inner(
        state,
        enemy_id,
        death_particles,
        player_chain,
        false,
        events,
    );
}

fn kill_enemy_inner(
    state: &mut SimState,
    enemy_id: u64,
    death_particles: bool,
    player_chain: bool,
    credit: bool,
    events: &mut Vec<SimEvent>,
) {
    let Some(idx) = state.enemies.iter().position(|e| e.id == enemy_id) else {
        return;
    };
    if state.enemies[idx].is_dead {
        return;
    }
    let e = state.enemies.remove(idx);
    remove_telegraph(&mut state.lasers, e.ai.telegraph_beam_id);
    threats::on_death(state, &e, events);

    let behavior = e.behavior.clone();
    if behavior.starts_with("boss_") {
        // A defeated boss ends its own committed hazards immediately. Add and
        // support enemies remain alive and keep their own independent attacks.
        state
            .projectiles
            .retain(|p| !(p.owner == "enemy" && p.source == behavior));
        state.lasers.retain(|hazard| hazard.source != behavior);
        state.traps.retain(|hazard| hazard.source != behavior);
        state.thunders.retain(|hazard| hazard.source != behavior);
        state
            .arena_cages
            .retain(|c| c.owner_id != enemy_id && c.source != behavior);
        state
            .boss_meteors
            .retain(|m| m.owner_id != enemy_id && m.source != behavior);
        state.shock_rings.retain(|r| r.owner_id != enemy_id);
        state
            .phalanx_spears
            .retain(|s| s.owner_id != enemy_id && s.source != behavior);
        state
            .refraction_nodes
            .retain(|n| n.owner_id != enemy_id && n.source != behavior);
        state
            .gravity_fields
            .retain(|g| g.owner_id != enemy_id && g.source != behavior);
    }
    let ecolor = enemy_color(&behavior, false);
    if death_particles {
        events.push(SimEvent::DeathExplosion {
            pos: e.pos,
            color: ecolor,
            behavior: behavior.clone(),
        });
    }

    if behavior.starts_with("boss_") {
        events.push(SimEvent::Audio {
            clip: "boss_die",
            volume: 1.0,
            pitch_jitter: 0.0,
            min_gap: 0.0,
        });
        state.hitstop = state.hitstop.max(0.12);
        events.push(SimEvent::BossDeath(e.pos, ecolor));
        events.push(SimEvent::BossDeathFlash);
        events.push(SimEvent::AudioCue("victory_fanfare"));
        state.fanfare_stamp = Some(state.time);
    } else {
        if e.is_elite || matches!(behavior.as_str(), "tank" | "bomber") {
            events.push(SimEvent::Audio {
                clip: "explode",
                volume: 0.8,
                pitch_jitter: 0.05,
                min_gap: 0.0,
            });
        } else {
            events.push(SimEvent::Audio {
                clip: "kill",
                volume: 0.6,
                pitch_jitter: 0.06,
                min_gap: 0.02,
            });
        }
        if e.is_elite {
            state.hitstop = state.hitstop.max(0.04);
        }
        events.push(SimEvent::KillBurst {
            pos: e.pos,
            color: ecolor,
            big: e.is_elite,
        });
    }

    // Elite volatile blast
    if e.elite_affix == "volatile" {
        events.push(SimEvent::DeathExplosion {
            pos: e.pos,
            color: [255, 100, 30],
            behavior: "bomber".to_string(),
        });
        events.push(SimEvent::Shockwave {
            pos: e.pos,
            color: ELITE_VOLATILE_COLOR,
            max_radius: ELITE_VOLATILE_BLAST_RADIUS,
            ttl: 0.32,
        });
        state.add_shake(14.0, None);
        let neighbor_ids: Vec<u64> = state
            .enemies
            .iter()
            .filter(|o| !o.is_dead && o.hp > 0 && dist(o.pos, e.pos) <= ELITE_VOLATILE_BLAST_RADIUS)
            .map(|o| o.id)
            .collect();
        for oid in neighbor_ids {
            if let Some(oi) = state.enemies.iter().position(|o| o.id == oid) {
                damage_enemy_idx(
                    state,
                    oi,
                    ELITE_VOLATILE_BLAST_DAMAGE,
                    false,
                    "volatile elite blast",
                    events,
                );
                if state.enemies.get(oi).is_some_and(|o| o.hp <= 0) {
                    kill_enemy_by_id(state, oid, true, false, events);
                }
            }
        }
        if dist(state.player.pos, e.pos) <= ELITE_VOLATILE_BLAST_RADIUS {
            damage_player(state, 20, "volatile elite blast", PLAYER_HIT_GRACE_SECONDS);
        }
    }

    // Elite splitter queues a 0.35s mitosis fracture before spawning clamped twins (no frame-0 contact hit).
    if e.elite_affix == "splitter" {
        let count = ELITE_SPLIT_COUNT.max(1);
        let child_hp = ((e.max_hp as f32) * ELITE_SPLIT_HP_FRAC).max(1.0) as i32;
        let ang0 = (e.spawn_index as f32 * 0.73).rem_euclid(TAU);
        let ang1 = ang0 + TAU / (count.max(2) as f32);
        let offsets = [
            Vec2::new(ang0.cos() * 28.0, ang0.sin() * 28.0),
            Vec2::new(ang1.cos() * 28.0, ang1.sin() * 28.0),
        ];
        state.pending_splits.push(PendingSplit {
            pos: e.pos,
            offsets,
            behavior: behavior.clone(),
            hp: child_hp,
            speed: e.speed,
            attack_mult: e.ai.attack_mult,
            delay_left: 0.35,
            total_delay: 0.35,
        });
        events.push(SimEvent::Shockwave {
            pos: e.pos,
            color: [165, 235, 130],
            max_radius: 44.0,
            ttl: 0.35,
        });
        events.push(SimEvent::AudioCue("split"));
    }

    if behavior == "tank" {
        tank_death_blast(state, e.pos, &behavior, events);
    }

    let cur_weapon = state.player.current_weapon.clone();
    state.pity.drop_mult =
        scavenger_drop_mult(&state.mutations)
            * crate::sim::ships::luck_mult(state)
            * state.items.stats.value(Stat::PowerupDrop);
    state.pity.hull_frac = state.player.hp as f32 / state.player.max_hp.max(1) as f32;
    spawn_loot_on_enemy_death(
        &behavior,
        e.pos,
        state.wave,
        &state.difficulty,
        &state.rules,
        Some(&cur_weapon),
        &mut state.pity,
        &mut state.rng,
        &mut state.powerups,
    );

    let mult = if e.is_elite {
        let bounty_mult = if credit && has_relic(&state.run_permanent_rewards, "relic_bounty_mark")
        {
            1.25
        } else {
            1.0
        };
        crate::sim::config::ELITE_SCORE_MULT * bounty_mult
    } else {
        1.0
    };
    let mult = if e.is_elite && state.sector.rules.elites_pay_double {
        mult * 2.0
    } else {
        mult
    };
    state.score.on_enemy_kill(&behavior, mult);
    crate::sim::sectors::on_kill(state, e.id, e.pos, behavior.starts_with("boss_"), events);
    if credit {
        let boss = behavior.starts_with("boss_");
        state.run_stats.on_kill(e.is_elite, boss, state.score.combo);
        if boss {
            state.run_stats.on_boss_kind(&behavior);
            if let Some((name, mark)) = crate::sim::power::upgrade_own_gun(state) {
                events.push(SimEvent::Popup {
                    pos: state.player.pos + Vec2::new(0.0, -60.0),
                    text: format!("{} MK {mark}", name.to_ascii_uppercase()),
                    color: [255, 224, 120],
                    big: true,
                });
            }
        }
    }

    if player_chain && state.chain.is_active(state.time) {
        chain_from(state, e.pos, events);
    }

    if credit {
        let double_elites =
            state.rules.elite_chance_mult >= 1.9 || state.sector.rules.elites_pay_double;
        let xp_gain = enemy_xp_value(&behavior, e.is_elite, double_elites);
        grant_xp(state, xp_gain, events);
        crate::sim::items::on_kill(state, &behavior, e.is_elite, e.pos, events);
        crate::sim::evolution::on_kill(state);
        let cap_gain = if behavior.starts_with("boss_") {
            ULTRA_CHARGE_BOSS
        } else if e.is_elite {
            ULTRA_CHARGE_ELITE
        } else if behavior == "swarm" {
            ULTRA_CHARGE_SWARM
        } else {
            ULTRA_CHARGE_KILL
        };
        charge_ultra_capacitor(state, cap_gain, events);

        if state.rules.vampire_hull {
            let heal = if behavior.starts_with("boss_") || e.is_elite {
                10
            } else {
                state.vampire_kill_counter += 1;
                if state.vampire_kill_counter >= 6 {
                    state.vampire_kill_counter = 0;
                    5
                } else {
                    0
                }
            };
            if heal > 0 {
                let recovered = (state.player.max_hp - state.player.hp).clamp(0, heal);
                if recovered > 0 {
                    state.player.hp += recovered;
                    events.push(SimEvent::Popup {
                        pos: state.player.pos,
                        text: format!("+{recovered} BLOOD"),
                        color: [255, 110, 145],
                        big: false,
                    });
                }
            }
        }

        let nova_stacks = state.mutations.stacks_of("shock_nova");
        if nova_stacks > 0 {
            let need = match nova_stacks {
                1 => 6,
                2 => 5,
                _ => 4,
            };
            state.shock_nova_counter += 1;
            if state.shock_nova_counter >= need {
                state.shock_nova_counter = 0;
                trigger_shock_nova(state, state.player.pos, events);
            }
        }

        let vol_stacks = state.mutations.stacks_of("volatile_kills");
        if vol_stacks > 0 {
            // A boss would level the arena, so only its blast counts.
            let hull = if e.is_boss() { 0 } else { e.max_hp };
            trigger_volatile_kill(state, e.pos, vol_stacks, hull, events);
        }
    }

    crate::sim::ships::on_kill(
        state,
        e.pos,
        e.is_elite || behavior.starts_with("boss_"),
        events,
    );
}

fn chain_from(state: &mut SimState, origin: Vec2, events: &mut Vec<SimEvent>) {
    if state.chain_hops_this_step >= CHAIN_HOPS_PER_STEP_MAX {
        return;
    }
    let candidates: Vec<(usize, Vec2, bool)> = state
        .enemies
        .iter()
        .enumerate()
        .map(|(i, e)| (i, e.pos, !e.is_dead && e.hp > 0))
        .collect();
    if let Some((target_idx, target_pos)) = find_chain_target(origin, &candidates) {
        state.chain_hops_this_step += 1;
        let tid = state.enemies[target_idx].id;
        let bolt = state.gun_hit(state.own_gun());
        let arc_dmg = ((bolt * 0.4 * state.families.power(Tag::Storm)).round() as i32).max(chain_arc_damage(10));
        state.chain.spawn_arc(origin, target_pos, state.time);
        events.push(SimEvent::HitParticles {
            pos: target_pos,
            color: CHAIN_ARC_COLOR,
        });
        damage_enemy_idx(state, target_idx, arc_dmg, false, "chain arc", events);
        if state
            .enemies
            .iter()
            .position(|e| e.id == tid)
            .is_some_and(|i| state.enemies[i].hp <= 0)
        {
            kill_enemy_by_id(state, tid, true, false, events);
        }
    }
}

fn tank_death_blast(
    state: &mut SimState,
    epos: Vec2,
    behavior_name: &str,
    events: &mut Vec<SimEvent>,
) {
    if behavior_name != "tank" {
        return;
    }
    events.push(SimEvent::Shockwave {
        pos: epos,
        color: [120, 255, 155],
        max_radius: TANK_DEATH_BLAST_RADIUS,
        ttl: 0.30,
    });
    if dist(epos, state.player.pos) < TANK_DEATH_BLAST_RADIUS {
        damage_player(
            state,
            TANK_DEATH_BLAST_DAMAGE,
            "tank death blast",
            PLAYER_HIT_GRACE_SECONDS,
        );
        state.add_shake(15.0, None);
    }
}

fn explode_player_shell(
    state: &mut SimState,
    p: &Projectile,
    ignore_enemy_id: Option<u64>,
    events: &mut Vec<SimEvent>,
) {
    let radius = match p.projectile_type.as_str() {
        "missile" => crate::sim::config::PLAYER_MISSILE_BLAST_RADIUS,
        "flak" => crate::sim::config::PLAYER_FLAK_BLAST_RADIUS,
        "mortar" => crate::sim::config::PLAYER_MORTAR_BLAST_RADIUS,
        _ => return,
    };
    let radius = radius * state.items.stats.value(Stat::BlastSize);
    crate::sim::families::on_blast(state, p.pos, radius, (p.damage as f32 * 0.8) as i32);
    let targets: Vec<(u64, f32)> = state
        .enemies
        .iter()
        .filter(|e| !e.is_dead && e.hp > 0 && Some(e.id) != ignore_enemy_id)
        .filter(|e| !p.hit_ids.contains(&e.id))
        .filter_map(|e| {
            let edge_distance = (dist(e.pos, p.pos) - e.radius).max(0.0);
            (edge_distance <= radius).then_some((e.id, edge_distance))
        })
        .collect();
    for (id, distance) in targets {
        let Some(idx) = state.enemies.iter().position(|e| e.id == id) else {
            continue;
        };
        let falloff = 1.0 - 0.5 * (distance / radius).clamp(0.0, 1.0);
        let damage = (p.damage as f32 * 0.8 * falloff).round().max(1.0) as i32;
        let source = match p.projectile_type.as_str() {
            "missile" => "heavy cannon blast",
            "mortar" => "siege mortar blast",
            _ => "flak blast",
        };
        damage_enemy_idx(state, idx, damage, p.is_crit, source, events);
        if state.enemies[idx].hp <= 0 {
            let epos = state.enemies[idx].pos;
            state.items.blast_kill = true;
            if state.runtime.enable_powerup_edges {
                kill_enemy_by_id(state, id, true, true, events);
            } else {
                kill_enemy_by_id(state, id, true, false, events);
                chain_from(state, epos, events);
            }
            state.items.blast_kill = false;
        }
    }
    let (blast_color, blast_ttl) = if p.projectile_type == "mortar" {
        (
            [255, 142, 66],
            crate::sim::config::PLAYER_MORTAR_BLAST_SECONDS,
        )
    } else {
        ([255, 184, 86], 0.32)
    };
    events.push(SimEvent::Shockwave {
        pos: p.pos,
        color: blast_color,
        max_radius: radius,
        ttl: blast_ttl,
    });
    // A cluster is several shells; cap their combined shake instead of adding
    // a full camera kick for each shell and every nearby casualty.
    if p.projectile_type == "mortar" {
        state.add_shake(crate::sim::config::PLAYER_MORTAR_SHAKE, Some(4.5));
    } else {
        state.add_shake(1.2, Some(3.0));
    }
}

fn spawn_cluster_shrapnel(
    state: &mut SimState,
    p: &Projectile,
    ignore_enemy_id: Option<u64>,
    events: &mut Vec<SimEvent>,
) {
    events.push(SimEvent::FlakDetonation(p.pos));
    explode_player_shell(state, p, ignore_enemy_id, events);
    let base_dmg = ((p.damage as f32) * 0.45).round().max(1.0) as i32;
    for base_deg in [0.0_f32, 90.0, 180.0, 270.0] {
        let ang = (base_deg + state.rng.range_f32(-20.0, 20.0)).to_radians();
        let sdir = Vec2::new(ang.cos(), ang.sin());
        let svel = sdir * state.rng.range_f32(340.0, 460.0);
        let spawn_pos = p.pos + sdir * 8.0;
        let ttl = state.rng.range_f32(0.24, 0.40);
        let mut shrap = Projectile::new(spawn_pos, svel, base_dmg, ttl, "player", "bullet");
        shrap.is_crit = p.is_crit;
        shrap.prev_pos = Some(p.pos);
        if let Some(id) = ignore_enemy_id {
            shrap.hit_ids.push(id);
        }
        state.projectiles.push(shrap);
    }
}

/// All player-shell retirement causes route through this single-use detonation
/// handler. Callers remove the projectile first and provide the direct target,
/// if any, so splash never reapplies that impact.
fn resolve_player_projectile_retirement(
    state: &mut SimState,
    projectile: &Projectile,
    direct_target: Option<u64>,
    events: &mut Vec<SimEvent>,
) {
    if projectile.owner != "player" {
        return;
    }
    if projectile.cluster_on_death {
        spawn_cluster_shrapnel(state, projectile, direct_target, events);
    } else if matches!(projectile.projectile_type.as_str(), "missile" | "mortar") {
        explode_player_shell(state, projectile, direct_target, events);
    }
}

fn explode_enemy_bomb(state: &mut SimState, p: &Projectile, events: &mut Vec<SimEvent>) {
    let blast_r = crate::sim::config::BOMB_BLAST_RADIUS;
    let blast_dmg = p.damage.max(crate::sim::config::BOMB_BLAST_MIN_DAMAGE);
    events.push(SimEvent::DeathExplosion {
        pos: p.pos,
        color: [255, 145, 90],
        behavior: "bomber_blast".to_string(),
    });
    if dist_sq(p.pos, state.player.pos) <= blast_r * blast_r {
        damage_player(state, blast_dmg, "enemy bomb", PLAYER_HIT_GRACE_SECONDS);
    }
    if p.weapon_name == crate::sim::behaviors::SKIP_BOMB {
        let next = crate::sim::behaviors::skip_bomb(p, state.room_radius, &state.map_type);
        state.projectiles.push(next);
    }
    if p.source == "boss_trapmaster" {
        let pool_dmg = (blast_dmg as f32 * 0.65).round().max(6.0) as i32;
        append_trap_capped(
            &mut state.traps,
            Trap::new(p.pos, 56.0, pool_dmg, 2.5, 0.35, "molten_pool").with_source(&p.source),
        );
    }
}

fn explode_slag_boulder(state: &mut SimState, p: &Projectile, events: &mut Vec<SimEvent>) {
    let blast_r = 68.0;
    let blast_dmg = p.damage.max(12);
    events.push(SimEvent::Shockwave {
        pos: p.pos,
        color: [255, 120, 75],
        max_radius: blast_r,
        ttl: 0.28,
    });
    events.push(SimEvent::Audio {
        clip: "explode",
        volume: 0.72,
        pitch_jitter: 0.05,
        min_gap: 0.05,
    });
    if dist_sq(p.pos, state.player.pos) <= blast_r * blast_r {
        damage_player(state, blast_dmg, "slag boulder", PLAYER_HIT_GRACE_SECONDS);
    }
    let shard_dmg = (blast_dmg / 2).max(5);
    for deg in [0.0_f32, 90.0, 180.0, 270.0] {
        let rad = deg.to_radians();
        let d = Vec2::new(rad.cos(), rad.sin());
        state.projectiles.push(
            Projectile::new(p.pos, d * 215.0, shard_dmg, 1.45, "enemy", "spread")
                .with_source(&p.source),
        );
    }
}

fn ultra_base_damage(state: &SimState) -> i32 {
    ULTRA_DAMAGE_BASE
        + (((state.effective_player_damage() as f32) * ULTRA_DAMAGE_MULT) as i32)
            .max(state.effect_damage(Tag::Storm, ULTRA_SECONDS))
        + state.player.current_weapon.rank.max(1) * 28
        + state.wave.max(1) * 12
}

fn ultra_damage_for_enemy(base_dmg: i32, boss_frac: f32, enemy: &Enemy) -> i32 {
    if enemy.is_boss() {
        let max_hp = enemy.ai.boss_max_hp.max(enemy.max_hp).max(enemy.hp).max(1);
        let frac_dmg = ((max_hp as f32) * boss_frac).round().max(1.0) as i32;
        base_dmg.max(frac_dmg)
    } else {
        base_dmg
    }
}

fn update_ultra_input(state: &mut SimState, input: &SimInput, dt: f32, events: &mut Vec<SimEvent>) {
    let ready = state.player.ultra_charges > 0 && state.time >= state.player.ultra_cd_until;
    if !ready {
        state.player.ultra_hold_armed = false;
        state.player.ultra_charge_t = 0.0;
        return;
    }

    // Optimized zero-latency rule: when holding 1–2 charges, fire Tier 1 immediately on press.
    if state.player.ultra_charges <= 2 {
        state.player.ultra_hold_armed = false;
        state.player.ultra_charge_t = 0.0;
        if input.ultra_pressed {
            trigger_ultra_tier(state, input, 1, events);
        }
        return;
    }

    // 3 or 4 charges accumulated: quick tap spends 1 charge (Tier 1); holding >= 0.30s unleashes
    // the full accumulated Overdrive tier (Tier 3 Glintstone Wave or Tier 4 Arena Cataclysm).
    if input.ultra_pressed && !state.player.ultra_hold_armed {
        if input.ultra_held {
            state.player.ultra_hold_armed = true;
            state.player.ultra_charge_t = 0.0;
        } else {
            trigger_ultra_tier(state, input, 1, events);
            return;
        }
    }

    if state.player.ultra_hold_armed {
        if input.ultra_held {
            state.player.ultra_charge_t += dt.max(0.0);
            if state.player.ultra_charge_t >= ULTRA_HOLD_SECONDS {
                let tier = if state.player.ultra_charges >= 4 {
                    4
                } else {
                    3
                };
                state.player.ultra_hold_armed = false;
                state.player.ultra_charge_t = 0.0;
                trigger_ultra_tier(state, input, tier, events);
            }
        } else {
            state.player.ultra_hold_armed = false;
            state.player.ultra_charge_t = 0.0;
            trigger_ultra_tier(state, input, 1, events);
        }
    }
}

fn trigger_ultra_tier(
    state: &mut SimState,
    input: &SimInput,
    tier: u8,
    events: &mut Vec<SimEvent>,
) {
    let spend = match tier {
        4 => 4,
        3 => 3,
        _ => 1,
    };
    if state.player.ultra_charges < spend || state.time < state.player.ultra_cd_until {
        return;
    }

    let mut aim = (input.aim_world - state.player.pos).normalized();
    if aim.length_squared() <= 1e-12 {
        aim = Vec2::new(1.0, 0.0);
    }
    let muzzle = state.player.pos + aim * 24.0;
    let base_dmg = ultra_base_damage(state);
    let beam_thickness = ULTRA_BEAM_THICKNESS;
    let beam_ttl = ULTRA_BEAM_TTL;

    let hit_enemy_ultra = |state: &mut SimState,
                           enemy_id: u64,
                           base_amount: i32,
                           boss_frac: f32,
                           events: &mut Vec<SimEvent>| {
        let Some(idx) = state.enemies.iter().position(|e| e.id == enemy_id) else {
            return;
        };
        if state.runtime.enable_powerup_edges && state.enemies[idx].is_dead {
            return;
        }
        let epos = state.enemies[idx].pos;
        let beh = state.enemies[idx].behavior.clone();
        let base_scaled =
            ((base_amount as f32) * state.mutations.ultra_damage_mult()).round() as i32;
        let amount = ultra_damage_for_enemy(base_scaled, boss_frac, &state.enemies[idx]);
        damage_enemy_idx(state, idx, amount, false, "ultra", events);
        events.push(SimEvent::HitParticles {
            pos: epos,
            color: enemy_color(&beh, false),
        });
        if state
            .enemies
            .iter()
            .position(|e| e.id == enemy_id)
            .is_some_and(|i| state.enemies[i].hp <= 0)
        {
            let chains = state.runtime.enable_powerup_edges;
            kill_enemy_by_id(state, enemy_id, true, chains, events);
            state.run_stats.on_ultra_kill();
        }
    };

    let spawn_player_beam = |state: &mut SimState,
                             start: Vec2,
                             dir: Vec2,
                             length: f32,
                             base_amount: i32,
                             boss_frac: f32,
                             thickness: f32,
                             color: [u8; 3],
                             events: &mut Vec<SimEvent>| {
        let end = start + dir * length;
        let bid = state.alloc_id();
        state.lasers.push(
            LaserBeam::new(
                start,
                end,
                base_amount,
                thickness,
                beam_ttl,
                0.0,
                color,
                "player",
            )
            .with_id(bid),
        );
        events.push(SimEvent::LaserBeamFx { start, end, color });
        let half_t = thickness * 0.5;
        state.projectiles.retain(|p| {
            if p.owner != "enemy" {
                return true;
            }
            let r = half_t + SimState::projectile_radius_of(&p.projectile_type) + 6.0;
            point_segment_distance_sq(p.pos, start, end) > r * r
        });
        state.refraction_nodes.retain(|n| {
            let r = half_t + n.radius;
            point_segment_distance_sq(n.pos, start, end) > r * r
        });
        let hit_ids: Vec<u64> = state
            .enemies
            .iter()
            .filter(|e| !e.is_dead && e.hp > 0)
            .filter(|e| {
                let r = half_t + SimState::enemy_radius_of(&e.behavior);
                point_segment_distance_sq(e.pos, start, end) <= r * r
            })
            .map(|e| e.id)
            .collect();
        for eid in hit_ids {
            hit_enemy_ultra(state, eid, base_amount, boss_frac, events);
        }
    };

    let rr = state.room_radius;
    let mut flash_r = 140.0;
    let flash_color: [u8; 3];

    if tier >= 4 {
        flash_r = rr * 1.4;
        flash_color = [255, 235, 160];
        let cataclysm_base = ((base_dmg as f32) * 3.0).round() as i32;
        state.projectiles.retain(|p| p.owner == "player");
        state.traps.clear();
        state.arena_cages.clear();
        state.boss_meteors.clear();
        state.shock_rings.clear();
        state.phalanx_spears.clear();
        state.refraction_nodes.clear();
        state.gravity_fields.clear();
        state.thunders.clear();
        state.lasers.retain(|l| l.owner == "player");

        for spoke in 0..8 {
            let ang = spoke as f32 * (TAU / 8.0);
            let dir = Vec2::new(ang.cos(), ang.sin());
            let end = state.player.pos + dir * (rr * 2.1);
            let bid = state.alloc_id();
            state.lasers.push(
                LaserBeam::new(
                    state.player.pos,
                    end,
                    cataclysm_base,
                    22.0,
                    0.24,
                    0.0,
                    [255, 220, 145],
                    "player",
                )
                .with_id(bid),
            );
            events.push(SimEvent::LaserBeamFx {
                start: state.player.pos,
                end,
                color: [255, 220, 145],
            });
        }
        let all_ids: Vec<u64> = state
            .enemies
            .iter()
            .filter(|e| !e.is_dead && e.hp > 0)
            .map(|e| e.id)
            .collect();
        for eid in all_ids {
            hit_enemy_ultra(state, eid, cataclysm_base, ULTRA_BOSS_TIER4_FRAC, events);
        }
        events.push(SimEvent::Shockwave {
            pos: state.player.pos,
            color: [255, 225, 150],
            max_radius: rr * 1.6,
            ttl: 0.45,
        });
        events.push(SimEvent::Popup {
            pos: state.player.pos + Vec2::new(0.0, 26.0),
            text: "CATACLYSM ULTRA!".to_string(),
            color: [255, 230, 140],
            big: true,
        });
        state.add_shake(20.0, None);
        state.hitstop = state.hitstop.max(0.11);
    } else if tier == 3 {
        flash_r = 210.0;
        flash_color = [135, 230, 255];
        let wave_dmg = ((base_dmg as f32) * 1.65).round() as i32;
        state.ultra_waves.push(UltraWave {
            pos: muzzle,
            dir: aim,
            speed: ULTRA_WAVE_SPEED,
            half_width: ULTRA_WAVE_HALF_WIDTH,
            damage: wave_dmg,
            boss_damage_frac: ULTRA_BOSS_TIER3_FRAC,
            ttl: ULTRA_WAVE_TTL,
            max_ttl: ULTRA_WAVE_TTL,
            hit_ids: Vec::with_capacity(16),
        });
        events.push(SimEvent::Shockwave {
            pos: muzzle,
            color: [135, 230, 255],
            max_radius: 170.0,
            ttl: 0.30,
        });
        events.push(SimEvent::Popup {
            pos: state.player.pos + Vec2::new(0.0, 24.0),
            text: "GLINTSTONE WAVE!".to_string(),
            color: [145, 235, 255],
            big: true,
        });
        state.add_shake(15.0, None);
        state.hitstop = state.hitstop.max(0.08);
    } else {
        let variant = state.player.ultra_variant_idx % 3;
        state.player.ultra_variant_idx = (variant + 1) % 3;
        if variant == 0 {
            flash_color = ULTRA_BEAM_COLOR;
            spawn_player_beam(
                state,
                muzzle,
                aim,
                rr * 2.1,
                base_dmg,
                ULTRA_BOSS_TIER1_FRAC,
                beam_thickness,
                ULTRA_BEAM_COLOR,
                events,
            );
            state.add_shake(12.0, None);
        } else if variant == 1 {
            flash_color = [255, 180, 180];
            let fan_dmg = ((base_dmg as f32) * 0.88) as i32;
            let mut hit_bosses: Vec<u64> = Vec::new();
            for deg in [-16.0_f32, 0.0, 16.0] {
                let d = aim.rotated_deg(deg);
                let end = muzzle + d * (rr * 1.95);
                let bid = state.alloc_id();
                state.lasers.push(
                    LaserBeam::new(
                        muzzle,
                        end,
                        fan_dmg,
                        beam_thickness * 0.82,
                        beam_ttl,
                        0.0,
                        [255, 180, 180],
                        "player",
                    )
                    .with_id(bid),
                );
                events.push(SimEvent::LaserBeamFx {
                    start: muzzle,
                    end,
                    color: [255, 180, 180],
                });
                let half_t = beam_thickness * 0.41;
                state.projectiles.retain(|p| {
                    if p.owner != "enemy" {
                        return true;
                    }
                    let r = half_t + SimState::projectile_radius_of(&p.projectile_type) + 5.0;
                    point_segment_distance_sq(p.pos, muzzle, end) > r * r
                });
                state.refraction_nodes.retain(|n| {
                    let r = half_t + n.radius;
                    point_segment_distance_sq(n.pos, muzzle, end) > r * r
                });
                let hit_ids: Vec<u64> = state
                    .enemies
                    .iter()
                    .filter(|e| !e.is_dead && e.hp > 0)
                    .filter(|e| {
                        let r = half_t + SimState::enemy_radius_of(&e.behavior);
                        point_segment_distance_sq(e.pos, muzzle, end) <= r * r
                    })
                    .map(|e| e.id)
                    .collect();
                for eid in hit_ids {
                    let is_boss = state
                        .enemies
                        .iter()
                        .find(|e| e.id == eid)
                        .is_some_and(|e| e.is_boss());
                    if is_boss {
                        if hit_bosses.contains(&eid) {
                            continue;
                        }
                        hit_bosses.push(eid);
                    }
                    hit_enemy_ultra(state, eid, fan_dmg, ULTRA_BOSS_TIER1_FRAC, events);
                }
            }
            state.add_shake(14.0, None);
        } else {
            let blast_r = ULTRA_BLAST_RADIUS;
            flash_r = blast_r;
            flash_color = [255, 220, 180];
            let blast_dmg = ((base_dmg as f32) * 0.70) as i32;
            let pulse_beam_dmg = ((base_dmg as f32) * 0.48) as i32;
            state.projectiles.retain(|p| {
                p.owner == "player" || dist_sq(p.pos, state.player.pos) > blast_r * blast_r
            });
            let mut hit_bosses: Vec<u64> = Vec::new();
            let hit_ids: Vec<u64> = state
                .enemies
                .iter()
                .filter(|e| !e.is_dead && e.hp > 0 && dist(e.pos, state.player.pos) <= blast_r)
                .map(|e| e.id)
                .collect();
            for eid in hit_ids {
                if state
                    .enemies
                    .iter()
                    .find(|e| e.id == eid)
                    .is_some_and(|e| e.is_boss())
                {
                    hit_bosses.push(eid);
                }
                hit_enemy_ultra(state, eid, blast_dmg, ULTRA_BOSS_TIER1_FRAC, events);
            }
            events.push(SimEvent::Shockwave {
                pos: state.player.pos,
                color: [255, 220, 180],
                max_radius: blast_r,
                ttl: 0.35,
            });
            events.push(SimEvent::PickupCollection {
                pos: state.player.pos,
                color: [255, 220, 180],
            });
            let end = muzzle + aim * (rr * 1.65);
            let bid = state.alloc_id();
            state.lasers.push(
                LaserBeam::new(
                    muzzle,
                    end,
                    pulse_beam_dmg,
                    beam_thickness * 0.78,
                    beam_ttl,
                    0.0,
                    [255, 210, 120],
                    "player",
                )
                .with_id(bid),
            );
            events.push(SimEvent::LaserBeamFx {
                start: muzzle,
                end,
                color: [255, 210, 120],
            });
            let half_t = beam_thickness * 0.39;
            let beam_hits: Vec<u64> = state
                .enemies
                .iter()
                .filter(|e| !e.is_dead && e.hp > 0)
                .filter(|e| {
                    let r = half_t + SimState::enemy_radius_of(&e.behavior);
                    point_segment_distance_sq(e.pos, muzzle, end) <= r * r
                })
                .map(|e| e.id)
                .collect();
            for eid in beam_hits {
                if hit_bosses.contains(&eid) {
                    continue;
                }
                hit_enemy_ultra(state, eid, pulse_beam_dmg, ULTRA_BOSS_TIER1_FRAC, events);
            }
            state.add_shake(16.0, None);
        }
        state.hitstop = state.hitstop.max(0.06);
    }

    if has_relic(&state.run_permanent_rewards, "relic_aegis_relay") {
        restore_reward_shield(state, 35, events);
    }
    if has_relic(&state.run_permanent_rewards, "relic_pulse_capacitor") {
        state.player.boost_energy = state.player.boost_max_energy;
        state.player.dash_charges = state.player.dash_max_charges;
    }
    state.player.invincibility_timer = state
        .player
        .invincibility_timer
        .max(state.temp_mods.ultra_cover);

    events.push(SimEvent::UltraFlash {
        pos: state.player.pos,
        color: flash_color,
        radius: flash_r,
    });
    events.push(SimEvent::Audio {
        clip: "ultra_fire",
        volume: if tier >= 3 { 1.0 } else { 0.9 },
        pitch_jitter: 0.0,
        min_gap: 0.0,
    });
    state.player.ultra_charges = (state.player.ultra_charges - spend).max(0);
    state.run_stats.on_ultra_use();
    let base_cd = if state.player.ultra_charges > 0 && tier == 1 {
        0.35
    } else {
        ULTRA_COOLDOWN * state.temp_mods.ultra_cd
    };
    state.player.ultra_cd_duration = base_cd.max(0.1);
    state.player.ultra_cd_until = state.time + state.player.ultra_cd_duration;
    events.push(SimEvent::ScreenFlashUltra(if tier >= 4 {
        1.35
    } else {
        1.0
    }));
}

fn trigger_repulsor_shockwave(state: &mut SimState, events: &mut Vec<SimEvent>) {
    state.repulsor.spawn_ring(state.player.pos, state.time);
    let mut enemy_stuns: Vec<(Vec2, &mut f32)> = state
        .enemies
        .iter_mut()
        .filter(|e| !e.is_dead && e.hp > 0)
        .map(|e| (e.pos, &mut e.stun_until))
        .collect();
    let rep_stats =
        apply_repulsor_shockwave(state.player.pos, &mut state.projectiles, &mut enemy_stuns);
    let r2 = crate::sim::config::REPULSOR_RANGE * crate::sim::config::REPULSOR_RANGE;
    let lasers = &mut state.lasers;
    for e in &mut state.enemies {
        if !e.is_dead && e.hp > 0 && (e.pos - state.player.pos).length_squared() <= r2 {
            e.stun_until = e
                .stun_until
                .max(state.time + crate::sim::config::REPULSOR_STUN_SECONDS);
            cancel_attack_for_interrupt(e, lasers, 0.65);
        }
    }
    events.push(SimEvent::RepulsorBlast {
        pos: state.player.pos,
        stunned_positions: rep_stats.stunned_positions,
    });
}

fn shorten_pending_fire_cooldown(state: &mut SimState, previous_fire_rate: f32) {
    let now = state.time;
    if now < state.player.laser_until
        || state.player.next_shot_time <= now
        || state.player.next_shot_time <= state.player.last_shot
    {
        return;
    }

    let current_fire_rate = state.effective_player_fire_rate();
    if current_fire_rate >= previous_fire_rate {
        return;
    }

    let weapon = &state.player.current_weapon;
    let min_cooldown = weapon_min_cooldown(weapon);
    let previous_interval = get_effective_fire_rate(weapon, previous_fire_rate).max(min_cooldown);
    let new_interval = get_effective_fire_rate(weapon, current_fire_rate).max(min_cooldown);
    if new_interval >= previous_interval {
        return;
    }

    // Preserve the cadence jitter already rolled for this shot; only move its deadline earlier.
    let jitter = weapon.cadence_jitter.clamp(0.0, 0.95);
    let scheduled_interval = state.player.next_shot_time - state.player.last_shot;
    let jitter_scale = (scheduled_interval / previous_interval).clamp(1.0 - jitter, 1.0 + jitter);
    let shortened_deadline = (state.player.last_shot + new_interval * jitter_scale)
        .max(state.player.last_shot + min_cooldown)
        .max(now);
    state.player.next_shot_time = state.player.next_shot_time.min(shortened_deadline);
}

fn shorten_active_ultra_cooldown(state: &mut SimState, previous_cooldown_mult: f32) {
    if state.temp_mods.ultra_cd >= previous_cooldown_mult
        || state.player.ultra_cd_until <= state.time
        || state.player.ultra_cd_duration <= 0.0
    {
        return;
    }

    let new_duration = (ULTRA_COOLDOWN * state.temp_mods.ultra_cd).max(0.1);
    if new_duration >= state.player.ultra_cd_duration {
        return;
    }

    let started_at = state.player.ultra_cd_until - state.player.ultra_cd_duration;
    let shortened_deadline = (started_at + new_duration).max(state.time);
    state.player.ultra_cd_until = state.player.ultra_cd_until.min(shortened_deadline);
    state.player.ultra_cd_duration = new_duration;
}

pub fn apply_boss_temp_reward(state: &mut SimState, key: &str, duration: i32) -> Vec<SimEvent> {
    let mut events = Vec::new();
    let k = key.trim().to_ascii_lowercase();
    let previous_fire_rate = state.effective_player_fire_rate();
    let previous_ultra_cooldown_mult = state.temp_mods.ultra_cd;
    let previous_dash_cooldown_mult = state.temp_mods.dash_cd_mult;
    if !apply_temp_reward(&mut state.active_temp_rewards, &k, duration) {
        return events;
    }
    state.last_reward_temp_key = k.clone();
    if k == "temp_ultra_flux" {
        state.player.ultra_charges =
            (state.player.ultra_charges + 1).min(state.player.ultra_max_charges);
    }
    state.temp_mods = recompute_temp_mods(&state.active_temp_rewards);
    shorten_pending_fire_cooldown(state, previous_fire_rate);
    shorten_active_ultra_cooldown(state, previous_ultra_cooldown_mult);
    if state.temp_mods.dash_cd_mult < previous_dash_cooldown_mult {
        shorten_dash_cooldown(
            &mut state.player,
            state.time,
            compute_dash_cd(
                state.dash_cd_difficulty,
                state.dash_cd_mult * state.temp_mods.dash_cd_mult,
            ),
        );
    }
    events.push(SimEvent::Audio {
        clip: "pickup_rare",
        volume: 0.8,
        pitch_jitter: 0.0,
        min_gap: 0.0,
    });
    events.push(SimEvent::PickupCollection {
        pos: state.player.pos,
        color: [255, 235, 170],
    });
    state.add_shake(5.0, None);
    events
}

pub fn apply_boss_perm_reward(state: &mut SimState, key: &str) -> Vec<SimEvent> {
    let mut events = Vec::new();
    let k = key.trim().to_ascii_lowercase();
    let previous_fire_rate = state.effective_player_fire_rate();
    let previous_dash_cooldown_mult = state.dash_cd_mult;
    let applied = apply_perm_reward(
        &mut state.player,
        &mut state.run_permanent_rewards,
        &k,
        &mut state.dash_cd_mult,
    );
    if applied {
        shorten_pending_fire_cooldown(state, previous_fire_rate);
        if state.dash_cd_mult < previous_dash_cooldown_mult {
            let dash_cd_mult = state.effective_dash_cd_mult();
            shorten_dash_cooldown(
                &mut state.player,
                state.time,
                compute_dash_cd(state.dash_cd_difficulty, dash_cd_mult),
            );
        }
        state.last_reward_perm_key = k;
        state.pending_boss_reward = None;
        events.push(SimEvent::Audio {
            clip: "pickup_rare",
            volume: 0.8,
            pitch_jitter: 0.0,
            min_gap: 0.0,
        });
        events.push(SimEvent::PickupCollection {
            pos: state.player.pos,
            color: [200, 235, 255],
        });
        state.add_shake(6.0, None);
    }
    events
}

pub fn apply_mutation_choice(state: &mut SimState, key: &str) -> Vec<SimEvent> {
    let mut events = Vec::new();
    let k = key.trim().to_ascii_lowercase();
    let Some(def) = crate::sim::mutations::mutation_def(&k) else {
        return events;
    };
    let prev_fr = state.effective_player_fire_rate();
    let prev_dash_mult = state.effective_dash_cd_mult();
    let rarity = state
        .pending_mutation_offer
        .as_ref()
        .and_then(|offer| {
            let slot = offer.options.iter().position(|m| m.key == k)?;
            offer.rarities.get(slot).copied()
        })
        .unwrap_or_default();
    let before = state.mutations.stacks_of(&k);
    for _ in 0..rarity.levels() {
        state.mutations.add_stack(&k);
    }
    let stacks = state.mutations.stacks_of(&k);
    if stacks > 0 {
        let gained = (stacks - before) as i32;
        if k == "core_hull" {
            state.player.max_hp += CORE_HULL * gained;
            state.player.hp += CORE_HULL * gained;
        } else if k == "core_barrier" {
            restore_reward_shield(state, CORE_BARRIER * gained, &mut events);
        }
        state.pending_mutation_offer = None;
        shorten_pending_fire_cooldown(state, prev_fr);
        if state.effective_dash_cd_mult() < prev_dash_mult {
            let dash_cd_mult = state.effective_dash_cd_mult();
            shorten_dash_cooldown(
                &mut state.player,
                state.time,
                compute_dash_cd(state.dash_cd_difficulty, dash_cd_mult),
            );
        }
        if k == "magnet_surge" {
            restore_reward_shield(state, 10, &mut events);
        }
        events.push(SimEvent::Audio {
            clip: "pickup_rare",
            volume: 0.85,
            pitch_jitter: 0.03,
            min_gap: 0.0,
        });
        events.push(SimEvent::Popup {
            pos: state.player.pos,
            text: format!("{} LV.{stacks}", def.title.to_ascii_uppercase()),
            color: def.accent,
            big: true,
        });
        events.push(SimEvent::PickupCollection {
            pos: state.player.pos,
            color: def.accent,
        });
        state.add_shake(5.0, None);
    }
    events
}

/// Spends one reroll to replace the open mutation draft. Returns true when a new offer is shown.
pub fn reroll_mutation_offer(state: &mut SimState) -> bool {
    if state.rerolls_left == 0 || state.pending_mutation_offer.is_none() {
        return false;
    }
    let Some(offer) = roll_mutation_offer(&state.mutations, &state.families.all_points(), state.level, &mut state.rng) else {
        return false;
    };
    state.rerolls_left -= 1;
    state.pending_mutation_offer = Some(offer);
    true
}

pub(crate) fn grant_xp(state: &mut SimState, raw_xp: i32, events: &mut Vec<SimEvent>) {
    if raw_xp <= 0 || state.player.hp <= 0 {
        return;
    }
    let mult = state.current_archetype().xp_mult
        * state.mutations.xp_mult()
        * state.meta.xp_mult()
        * state.items.stats.value(Stat::Xp);
    let gained = ((raw_xp as f32) * mult).round().max(1.0) as i32;
    state.xp += gained;
    while state.xp >= state.xp_next {
        state.xp -= state.xp_next;
        state.level += 1;
        state.player.max_hp += LEVEL_HULL;
        state.player.hp += LEVEL_HULL;
        state.xp_next = crate::sim::mutations::xp_threshold_for_level(state.level);
        state.pending_level_ups += 1;
        let mag_stacks = state.mutations.stacks_of("magnet_surge") as i32;
        if mag_stacks > 0 {
            restore_reward_shield(state, mag_stacks * 10, events);
        }
        events.push(SimEvent::Popup {
            pos: state.player.pos + Vec2::new(0.0, -28.0),
            text: format!(
                "LEVEL {}  +{}% DAMAGE  +{LEVEL_HULL} HULL",
                state.level,
                (LEVEL_DAMAGE * 100.0).round() as i32
            ),
            color: [120, 245, 215],
            big: true,
        });
        events.push(SimEvent::Shockwave {
            pos: state.player.pos,
            color: [120, 245, 215],
            max_radius: 110.0,
            ttl: 0.35,
        });
    }
}

fn charge_ultra_capacitor(state: &mut SimState, amount: f32, events: &mut Vec<SimEvent>) {
    if amount <= 0.0 || state.player.ultra_charges >= state.player.ultra_max_charges {
        return;
    }
    let mult = (state.current_archetype().ultra_charge_mult
        * state.mutations.ultra_charge_mult()
        * state.meta.ultra_charge_mult()
        * state.score.overdrive_tier().ultra_charge_mult()
        * state.items.stats.value(Stat::UltraCharge))
    .min(ULTRA_CHARGE_MULT_CAP);
    state.ultra_capacitor += amount * mult;
    while state.ultra_capacitor >= ULTRA_CAPACITOR_COST
        && state.player.ultra_charges < state.player.ultra_max_charges
    {
        state.ultra_capacitor -= ULTRA_CAPACITOR_COST;
        state.player.ultra_charges += 1;
        events.push(SimEvent::Popup {
            pos: state.player.pos + Vec2::new(0.0, -44.0),
            text: "+1 ULTRA".to_string(),
            color: [255, 195, 95],
            big: true,
        });
        events.push(SimEvent::AudioCue("pickup_rare"));
    }
}

fn maybe_open_pending_mutation_draft(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if state.game_over
        || state.victory_pending
        || state.player.hp <= 0
        || state.pending_boss_reward.is_some()
        || state.pending_mutation_offer.is_some()
        || state.pending_level_ups == 0
    {
        return;
    }
    if let Some(offer) = roll_mutation_offer(&state.mutations, &state.families.all_points(), state.level, &mut state.rng) {
        state.pending_level_ups -= 1;
        state.pending_mutation_offer = Some(offer);
        events.push(SimEvent::Audio {
            clip: "reward_open",
            volume: 0.72,
            pitch_jitter: 0.04,
            min_gap: 0.0,
        });
        events.push(SimEvent::MutationDraftOpened);
    } else {
        // All mutations maxed: convert surplus levels into immediate sustain + Ultra.
        state.pending_level_ups -= 1;
        let heal = (state.player.max_hp - state.player.hp).clamp(0, 20);
        state.player.hp += heal;
        restore_reward_shield(state, 20, events);
        charge_ultra_capacitor(state, ULTRA_CHARGE_MAXED_LEVEL, events);
        events.push(SimEvent::Popup {
            pos: state.player.pos,
            text: "MAXED BONUS!".to_string(),
            color: [255, 224, 120],
            big: true,
        });
    }
}

fn trigger_dash_missiles(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let stacks = state.mutations.stacks_of("dash_missiles");
    if stacks == 0 {
        return;
    }
    let count = (stacks as usize) + 1; // 2 / 3 / 4 micro-rockets
    let base_dmg = state.effect_damage(Tag::Blast, PHASE_MISSILE_SECONDS).max(6);
    let base_ang = state
        .player
        .dash_direction
        .y
        .atan2(state.player.dash_direction.x);
    for i in 0..count {
        let spread = if count == 1 {
            0.0
        } else {
            ((i as f32) / ((count - 1) as f32) - 0.5) * 1.7 + PI
        };
        let ang = base_ang + spread;
        let dir = Vec2::new(ang.cos(), ang.sin());
        let mut p = Projectile::new(
            state.player.pos + dir * 14.0,
            dir * 420.0,
            base_dmg,
            2.4,
            "player",
            "missile",
        );
        p.homing_left = 2.4;
        p.weapon_name = "phase_missile".to_string();
        state.projectiles.push(p);
    }
    events.push(SimEvent::AudioCue("drone_fire"));
}

fn trigger_shock_nova(state: &mut SimState, origin: Vec2, events: &mut Vec<SimEvent>) {
    let radius = 128.0 * state.items.stats.value(Stat::BlastSize);
    let dmg = state.effect_damage(Tag::Blast, PULSE_NOVA_SECONDS).max(14);
    crate::sim::families::on_blast(state, origin, radius, dmg);
    events.push(SimEvent::Shockwave {
        pos: origin,
        color: [110, 222, 255],
        max_radius: radius,
        ttl: 0.34,
    });
    events.push(SimEvent::AudioCue("meteor_impact"));
    state.add_shake(7.0, Some(9.0));
    let r2 = radius * radius;
    for p in &mut state.projectiles {
        if p.owner == "enemy" && dist_sq(p.pos, origin) <= r2 {
            let d = p.pos - origin;
            let n = if d.length_squared() > 1e-4 {
                d.normalized()
            } else {
                Vec2::new(1.0, 0.0)
            };
            p.vel = n * p.vel.length().max(260.0);
        }
    }
    let hit_ids: Vec<u64> = state
        .enemies
        .iter()
        .filter(|e| !e.is_dead && e.hp > 0 && dist_sq(e.pos, origin) <= r2)
        .map(|e| e.id)
        .collect();
    for eid in hit_ids {
        if let Some(ei) = state.enemies.iter().position(|e| e.id == eid) {
            state.enemies[ei].stun_until = state.enemies[ei].stun_until.max(state.time + 0.28);
            damage_enemy_idx(state, ei, dmg, false, "pulse nova", events);
            if state.enemies.get(ei).is_some_and(|e| e.hp <= 0) {
                kill_enemy_by_id(state, eid, true, false, events);
            }
        }
    }
}

fn trigger_volatile_kill(
    state: &mut SimState,
    origin: Vec2,
    stacks: u8,
    victim_hull: i32,
    events: &mut Vec<SimEvent>,
) {
    let radius = (74.0 + (stacks as f32) * 14.0) * state.items.stats.value(Stat::BlastSize);
    let hull = victim_hull as f32 * DETONATOR_HULL[stacks.min(3) as usize] * state.families.power(Tag::Blast);
    let dmg = hull.round() as i32 + state.effect_damage(Tag::Blast, DETONATOR_SECONDS).max(4);
    crate::sim::families::on_blast(state, origin, radius, dmg);
    events.push(SimEvent::Shockwave {
        pos: origin,
        color: [255, 145, 92],
        max_radius: radius,
        ttl: 0.24,
    });
    let r2 = radius * radius;
    let hit_ids: Vec<u64> = state
        .enemies
        .iter()
        .filter(|e| !e.is_dead && e.hp > 0 && dist_sq(e.pos, origin) <= r2)
        .map(|e| e.id)
        .collect();
    for eid in hit_ids {
        if let Some(ei) = state.enemies.iter().position(|e| e.id == eid) {
            damage_enemy_idx(state, ei, dmg, false, "detonator", events);
            if state.enemies.get(ei).is_some_and(|e| e.hp <= 0) {
                kill_enemy_by_id(state, eid, true, false, events);
            }
        }
    }
}

fn chain_from_chance(
    state: &mut SimState,
    origin: Vec2,
    is_crit: bool,
    events: &mut Vec<SimEvent>,
) {
    let stacks = state.mutations.stacks_of("chain_arc");
    if stacks == 0 || state.chain_hops_this_step >= CHAIN_HOPS_PER_STEP_MAX {
        return;
    }
    let chance = crate::sim::mutations::CHAIN_ARC_CHANCE[stacks.min(3) as usize];
    if !is_crit && state.rng.f32() >= chance {
        return;
    }
    let candidates: Vec<(usize, Vec2, bool)> = state
        .enemies
        .iter()
        .enumerate()
        .map(|(i, e)| {
            (
                i,
                e.pos,
                !e.is_dead && e.hp > 0 && dist_sq(e.pos, origin) > 4.0,
            )
        })
        .collect();
    if let Some((target_idx, target_pos)) = find_chain_target(origin, &candidates) {
        state.chain_hops_this_step += 1;
        let tid = state.enemies[target_idx].id;
        let arc_dmg = (state.gun_hit(state.own_gun())
            * ARC_SHARE[stacks.min(3) as usize]
            * state.families.power(Tag::Storm))
            .round()
            .max(2.0) as i32;
        state.chain.spawn_arc(origin, target_pos, state.time);
        events.push(SimEvent::HitParticles {
            pos: target_pos,
            color: CHAIN_ARC_COLOR,
        });
        damage_enemy_idx(state, target_idx, arc_dmg, false, "arc conduit", events);
        if state
            .enemies
            .iter()
            .position(|e| e.id == tid)
            .is_some_and(|i| state.enemies[i].hp <= 0)
        {
            kill_enemy_by_id(state, tid, true, false, events);
        }
    }
}

fn complete_loot_drone(state: &mut SimState, pos: Vec2, events: &mut Vec<SimEvent>) {
    let bonus_score = 500 * state.wave.max(1);
    state.score.score += ((bonus_score as f32) * state.score.score_mult) as i32;
    grant_xp(state, LOOT_DRONE_XP, events);
    charge_ultra_capacitor(state, ULTRA_CHARGE_LOOT_DRONE, events);
    if state.rules.pickups_enabled {
        let wkey = crate::sim::weapons::get_upgrade_key_for_wave(
            state.wave + 1,
            Some(&state.player.current_weapon),
            &mut state.rng,
        );
        state.powerups.push(crate::sim::powerup::PowerUp::new(
            pos + Vec2::new(-18.0, 0.0),
            "weapon",
            Some(wkey.to_string()),
        ));
        let sustain = if state.rules.vampire_hull {
            "shield"
        } else {
            "heal"
        };
        state.powerups.push(crate::sim::powerup::PowerUp::new(
            pos + Vec2::new(18.0, 0.0),
            sustain,
            None,
        ));
    }
    let reward = crate::sim::items::SCRAP_OBJECTIVE + state.wave / 2;
    crate::sim::items::pay(state, reward as f32, pos, events);
                events.push(SimEvent::ObjectiveCompleted {
        pos,
        label: "LOOT DRONE DOWN!",
    });
    events.push(SimEvent::Shockwave {
        pos,
        color: [255, 214, 92],
        max_radius: 120.0,
        ttl: 0.36,
    });
    events.push(SimEvent::AudioCue("pickup_rare"));
    events.push(SimEvent::Popup {
        pos,
        text: format!("+{LOOT_DRONE_XP} XP  +{bonus_score}"),
        color: [255, 224, 110],
        big: true,
    });
    state.add_shake(8.0, None);
}

fn tick_elite_menders(
    state: &mut SimState,
    enemy_dt: f32,
    visual_dt: f32,
    events: &mut Vec<SimEvent>,
) {
    let mut pulses = Vec::new();
    for enemy in &mut state.enemies {
        enemy.ai.mender_pulse = (enemy.ai.mender_pulse - visual_dt * 2.0).max(0.0);
        if enemy.is_dead || enemy.hp <= 0 || !enemy.is_elite || enemy.elite_affix != "mender" {
            continue;
        }
        if enemy.is_stunned(state.time) {
            continue;
        }
        enemy.ai.mender_cd = (enemy.ai.mender_cd - enemy_dt).max(0.0);
        if enemy.ai.mender_cd <= 0.0 && !enemy.ai.lone_mender {
            enemy.ai.mender_cd = ELITE_MENDER_INTERVAL;
            pulses.push((enemy.id, enemy.pos));
        }
    }

    for (mender_id, mender_pos) in pulses {
        let mut candidates: Vec<(f32, f32, u64)> = state
            .enemies
            .iter()
            .filter(|ally| {
                ally.id != mender_id
                    && !ally.is_dead
                    && ally.hp > 0
                    && !ally.is_boss()
                    && ally.hp < ally.max_hp
                    && dist_sq(ally.pos, mender_pos) <= ELITE_MENDER_RADIUS * ELITE_MENDER_RADIUS
                    && (!state.runtime.enable_obstacles
                        || state.obstacles.iter().all(|obstacle| {
                            point_segment_distance_sq(obstacle.pos, mender_pos, ally.pos)
                                > obstacle.radius * obstacle.radius
                        }))
            })
            .map(|ally| {
                (
                    ally.hp as f32 / ally.max_hp.max(1) as f32,
                    dist_sq(ally.pos, mender_pos),
                    ally.id,
                )
            })
            .collect();
        candidates.sort_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then_with(|| a.1.total_cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
        });

        let mut healed_any = false;
        for &(_, _, target_id) in candidates.iter().take(2) {
            if let Some(target) = state.enemies.iter_mut().find(|enemy| enemy.id == target_id) {
                let heal_amt = ELITE_MENDER_HEAL + (target.max_hp as f32 * 0.12).round() as i32;
                let prev_hp = target.hp;
                target.hp = (target.hp + heal_amt).min(target.max_hp);
                let healed = target.hp - prev_hp;
                if healed > 0 {
                    healed_any = true;
                    events.push(SimEvent::HitParticles {
                        pos: target.pos,
                        color: ELITE_MENDER_COLOR,
                    });
                    events.push(SimEvent::Popup {
                        pos: target.pos,
                        text: format!("+{healed}"),
                        color: ELITE_MENDER_COLOR,
                        big: false,
                    });
                    events.push(SimEvent::TetherBeam {
                        from: mender_pos,
                        to: target.pos,
                        color: ELITE_MENDER_COLOR,
                    });
                }
            }
        }
        if healed_any {
            if let Some(mender) = state.enemies.iter_mut().find(|enemy| enemy.id == mender_id) {
                mender.ai.mender_pulse = 0.8;
            }
        }
    }
}

fn tick_engineer_support(
    state: &mut SimState,
    enemy_dt: f32,
    visual_dt: f32,
    events: &mut Vec<SimEvent>,
) {
    const ENGINEER_SUPPORT_RADIUS: f32 = 165.0;
    const ENGINEER_SUPPORT_INTERVAL: f32 = 3.6;
    const ENGINEER_SUPPORT_COLOR: [u8; 3] = [95, 245, 195];

    let mut pulses = Vec::new();
    for enemy in &mut state.enemies {
        enemy.ai.support_pulse = (enemy.ai.support_pulse - visual_dt * 2.0).max(0.0);
        if enemy.is_dead || enemy.hp <= 0 || enemy.behavior != "engineer" {
            continue;
        }
        if enemy.is_stunned(state.time) {
            continue;
        }
        enemy.ai.support_cd = (enemy.ai.support_cd - enemy_dt).max(0.0);
        if enemy.ai.support_cd <= 0.0 {
            enemy.ai.support_cd = ENGINEER_SUPPORT_INTERVAL;
            pulses.push((enemy.id, enemy.pos));
        }
    }

    for (eng_id, eng_pos) in pulses {
        let target_id = state
            .enemies
            .iter()
            .filter(|ally| {
                if ally.id == eng_id || ally.is_dead || ally.hp <= 0 || ally.is_boss() {
                    return false;
                }
                if dist_sq(ally.pos, eng_pos) > ENGINEER_SUPPORT_RADIUS * ENGINEER_SUPPORT_RADIUS {
                    return false;
                }
                let cap = (ally.max_hp as f32 * 0.25).round().max(8.0) as i32;
                ally.shield < cap
            })
            .min_by(|a, b| {
                a.shield
                    .cmp(&b.shield)
                    .then_with(|| dist_sq(a.pos, eng_pos).total_cmp(&dist_sq(b.pos, eng_pos)))
                    .then_with(|| a.id.cmp(&b.id))
            })
            .map(|ally| ally.id);

        let Some(target_id) = target_id else {
            continue;
        };
        if let Some(target) = state.enemies.iter_mut().find(|enemy| enemy.id == target_id) {
            let cap = (target.max_hp as f32 * 0.25).round().max(8.0) as i32;
            let gain = (cap - target.shield).min(8);
            if gain > 0 {
                target.shield += gain;
                events.push(SimEvent::TetherBeam {
                    from: eng_pos,
                    to: target.pos,
                    color: ENGINEER_SUPPORT_COLOR,
                });
                events.push(SimEvent::Popup {
                    pos: target.pos,
                    text: format!("+{gain} SHIELD"),
                    color: ENGINEER_SUPPORT_COLOR,
                    big: false,
                });
                if let Some(eng) = state.enemies.iter_mut().find(|enemy| enemy.id == eng_id) {
                    eng.ai.support_pulse = 0.8;
                }
            }
        }
    }
}

fn tick_active_elites(state: &mut SimState, enemy_dt: f32, events: &mut Vec<SimEvent>) {
    if enemy_dt <= 0.0 {
        return;
    }
    let now = state.time;
    for enemy in &mut state.enemies {
        if enemy.is_dead || enemy.hp <= 0 || !enemy.is_elite || enemy.is_stunned(now) {
            continue;
        }
        if enemy.elite_affix == "shielded" {
            let cap = if enemy.ai.shield_max > 0 {
                enemy.ai.shield_max
            } else {
                ((enemy.max_hp as f32) * crate::sim::config::ELITE_SHIELDED_HP_FRAC)
                    .round()
                    .max(1.0) as i32
            };
            enemy.ai.shield_max = cap;
            if enemy.shield < cap {
                if enemy.ai.shield_channel_left > 0.0 {
                    enemy.ai.shield_channel_left =
                        (enemy.ai.shield_channel_left - enemy_dt).max(0.0);
                    if enemy.ai.shield_channel_left <= 0.0 {
                        let restore = ((cap as f32) * 0.35).round().max(4.0) as i32;
                        let added = (cap - enemy.shield).min(restore);
                        enemy.shield += added;
                        enemy.ai.shield_regen_idle = 0.0;
                        if added > 0 {
                            events.push(SimEvent::Popup {
                                pos: enemy.pos + Vec2::new(0.0, -14.0),
                                text: format!("+{added} AEGIS"),
                                color: [110, 225, 255],
                                big: false,
                            });
                            events.push(SimEvent::Shockwave {
                                pos: enemy.pos,
                                color: [110, 225, 255],
                                max_radius: enemy.radius * 2.4,
                                ttl: 0.28,
                            });
                        }
                    }
                } else {
                    enemy.ai.shield_regen_idle += enemy_dt;
                    if enemy.ai.shield_regen_idle >= 3.5 {
                        enemy.ai.shield_channel_left = 0.80;
                    }
                }
            }
        } else if enemy.elite_affix == "warden" && enemy.ai.elite_action_cd <= 0.0 {
            enemy.ai.elite_action_cd = 4.5;
            events.push(SimEvent::Shockwave {
                pos: enemy.pos,
                color: [145, 200, 255],
                max_radius: crate::sim::config::ELITE_WARD_RADIUS,
                ttl: 0.35,
            });
        }
    }
}

/// Rolls and offers the reward for a cleared boss wave.
pub(crate) fn open_boss_reward(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let (temp_options, perm_options) = roll_boss_rewards(
        &state.active_temp_rewards,
        &state.last_reward_temp_key,
        &state.last_reward_perm_key,
        &state.player,
        state.dash_cd_mult,
        &state.run_permanent_rewards,
        state.rules.pickups_enabled,
        &mut state.rng,
    );
    state.pending_boss_reward = Some(BossRewardOffer {
        temp_options,
        perm_options,
    });
    events.push(SimEvent::Audio {
        clip: "reward_open",
        volume: 0.8,
        pitch_jitter: 0.0,
        min_gap: 0.0,
    });
    events.push(SimEvent::BossRewardOpened);
}

pub fn step(state: &mut SimState, input: &SimInput, raw_dt: f32) -> Vec<SimEvent> {
    let mut events = Vec::with_capacity(16);
    if state.game_over || crate::sim::intermission::waiting(state) {
        return events;
    }

    let dt = raw_dt.clamp(0.0, 1.0 / 30.0);
    if input.dash_pressed {
        let direction = if input.move_dir.length_squared() > 1e-12 {
            input.move_dir
        } else {
            input.aim_world - state.player.pos
        };
        state.buffered_dash = Some((direction, state.time + DASH_BUFFER_SECONDS));
    }
    if state.hitstop > 0.0 {
        state.buffered_ultra |= input.ultra_pressed;
        state.hitstop = (state.hitstop - dt).max(0.0);
        return events;
    }
    state.pending_player_damage.clear();
    state.chain_hops_this_step = 0;
    let hull_before = (state.player.hp, state.player.max_hp);

    state.time += dt;
    tick_powerups(&mut state.powerups, dt);
    if state.player.invincibility_timer > 0.0 {
        state.player.invincibility_timer = (state.player.invincibility_timer - dt).max(0.0);
    }

    expire_timed_effects(&mut state.player, state.time);
    expire_weapon_pickup(&mut state.player, state.time);

    let slow_on = timed_active(state.player.time_slow_until, state.time);
    if state.time_slow_was_on && !slow_on {
        events.push(SimEvent::AudioCue("time_slow_off"));
    }
    state.time_slow_was_on = slow_on;
    let enemy_dt = dt
        * enemy_time_scale(&state.player, state.time)
        * state.focus.enemy_time_scale(state.time)
        * state.temp_mods.hostile_speed
        * state.rules.overclock_mult;
    state.enemy_time += enemy_dt;
    state.arena_mechanic_timer += dt;
    state.mutations.tick_orbits(dt);
    for enemy in &mut state.enemies {
        enemy.ai.reflect_cd_left = (enemy.ai.reflect_cd_left - enemy_dt).max(0.0);
    }

    let dash_cd_mult = state.effective_dash_cd_mult();
    recharge_dash(
        &mut state.player,
        state.time,
        state.dash_cd_difficulty,
        dash_cd_mult,
    );
    if let Some((direction, expires)) = state.buffered_dash {
        if state.time > expires {
            state.buffered_dash = None;
        } else if state.player.dash_charges > 0 && !state.player.is_dashing {
            state.buffered_dash = None;
            trigger_dash(state, direction, &mut events);
        }
    }
    if std::mem::take(&mut state.buffered_ultra) {
        let mut buffered = input.clone();
        buffered.ultra_pressed = true;
        update_ultra_input(state, &buffered, dt, &mut events);
    } else {
        update_ultra_input(state, input, dt, &mut events);
    }

    let boost_requested =
        input.boost_held && (input.move_dir.length_squared() > 0.0 || state.player.is_dashing);
    let has_inf_boost = state.has_infinite_boost();
    let is_boosting = update_boost(
        &mut state.player,
        dt,
        boost_requested,
        state.time,
        has_inf_boost,
    );

    if state.player.damage_flash_timer > 0.0 {
        state.player.damage_flash_timer = (state.player.damage_flash_timer - dt).max(0.0);
    }
    for e in &mut state.enemies {
        if e.hit_flash_timer > 0.0 {
            e.hit_flash_timer = (e.hit_flash_timer - dt).max(0.0);
        }
        if e.is_boss() {
            crate::sim::stagger::tick_break_gauge(e, dt);
        }
        if e.is_elite {
            events.push(SimEvent::EliteAura {
                pos: e.pos,
                color: elite_affix_color(&e.elite_affix),
            });
        }
    }

    // Spawn next wave when cooldown elapsed
    if !state.wave_active && (state.time - state.last_wave_clear) >= WAVE_COOLDOWN_S {
        state.wave_active = true;
        crate::sim::items::on_wave_start(state);
        let barrier = CORE_BARRIER * state.mutations.stacks_of("core_barrier") as i32;
        restore_reward_shield(
            state,
            state.temp_mods.shield_on_spawn + barrier,
            &mut events,
        );
        if state.player.dash_charges < state.player.dash_max_charges
            && has_relic(&state.run_permanent_rewards, "relic_cold_start")
        {
            state.player.dash_cooldown = state.time;
            let dash_cd_mult = state.effective_dash_cd_mult();
            recharge_dash(
                &mut state.player,
                state.time,
                state.dash_cd_difficulty,
                dash_cd_mult,
            );
        }
        let deep = victory::current_mult(state);
        state.run_stats.depth = victory::depth(state);
        let spawned = spawn_wave_after(
            state.wave,
            &state.difficulty,
            &state.map_type,
            state.room_radius,
            crate::sim::sectors::enemy_cap(state, state.max_enemies + deep.extra_enemies),
            &crate::sim::sectors::spawn_rules(state),
            state.player.pos,
            &mut state.next_entity_id,
            &mut state.wave_theme,
            &mut state.rng,
        );
        state.enemy_combo_value = spawned.combo_value;
        state.enemy_combo_text = spawned.combo_text;
        let intro_hint = spawned.intro_hint;
        let theme_name = spawned.theme_name;
        for mut e in spawned.enemies {
            victory::harden(&mut e, deep);
            crate::sim::sectors::shape_enemy(state, &mut e);
            assign_run_keys(&mut e, &mut state.enemy_spawn_count);
            state.enemies.push(e);
        }

        let is_boss_wave = state.enemies.iter().any(|e| e.is_boss());
        state.arena_event = begin_wave_event(
            state.wave,
            is_boss_wave,
            state.room_radius,
            &state.map_type,
            &mut state.rng,
        );
        if let Some(choice) = state.sector.rules.forced_event {
            state.arena_event = build_wave_event(
                choice,
                state.wave,
                state.room_radius,
                &state.map_type,
                &mut state.rng,
            );
        }
        crate::sim::sectors::on_wave_start(state, &mut events);
        state.objective = spawn_wave_objective(
            state.wave,
            is_boss_wave,
            state.room_radius,
            &state.map_type,
            state.player.pos,
            &mut state.rng,
        );

        if let Some(ev) = &state.arena_event {
            events.push(SimEvent::AudioCue("event_warn"));
            if matches!(ev, ArenaEvent::NebulaCloud(_)) {
                events.push(SimEvent::AudioCue("nebula_hum"));
            }
        }

        if let Some(boss) = state.enemies.iter().find(|e| e.is_boss()) {
            let btitle = boss_title(&boss.behavior);
            events.push(SimEvent::Audio {
                clip: "boss_warn",
                volume: 0.9,
                pitch_jitter: 0.0,
                min_gap: 0.0,
            });
            events.push(SimEvent::Banner {
                title: "BOSS INCOMING".to_string(),
                subtitle: btitle,
                color: [255, 120, 120],
                duration: 2.6,
            });
        } else {
            let suffix = state
                .arena_event
                .as_ref()
                .map(|ev| format!("  -  {}", ev.display_name().to_ascii_uppercase()))
                .unwrap_or_default();
            let subtitle = if let Some(intro) = intro_hint {
                format!(
                    "NEW THREAT: {intro}  -  {} hostiles{suffix}",
                    state.enemies.len()
                )
            } else {
                format!(
                    "{}  -  {} hostiles{}",
                    theme_name.map_or_else(|| state.difficulty.to_ascii_uppercase(), str::to_string),
                    state.enemies.len(),
                    suffix
                )
            };
            if victory::starts_depth(state) {
                events.push(SimEvent::Banner {
                    title: format!("DEPTH {}", victory::depth(state)),
                    subtitle: format!("WAVE {:02}  -  Enemies are tougher and hit harder", state.wave),
                    color: [255, 203, 125],
                    duration: 2.6,
                });
            } else {
                events.push(SimEvent::Banner {
                    title: format!("WAVE {:02}", state.wave),
                    subtitle,
                    color: [200, 230, 255],
                    duration: 2.0,
                });
            }
        }
    }

    let mut hit_shake = 0.0_f32;

    // Vortex aura DPS
    if state.time < state.player.vortex_until {
        let vr = state.player.vortex_radius;
        events.push(SimEvent::VortexSwirl {
            pos: state.player.pos,
            time: state.time,
            radius: vr,
        });
        let vr2 = vr * vr;
        let dps = state.player.vortex_dps;
        let ppos = state.player.pos;
        let mut kills = Vec::new();
        for i in 0..state.enemies.len() {
            if state.enemies[i].is_dead || state.enemies[i].hp <= 0 {
                continue;
            }
            if dist_sq(state.enemies[i].pos, ppos) <= vr2 {
                state.enemies[i].vortex_acc += dps * dt;
                let dmg = state.enemies[i].vortex_acc as i32;
                state.enemies[i].vortex_acc -= dmg as f32;
                if dmg > 0 {
                    let eid = state.enemies[i].id;
                    damage_enemy_idx(state, i, dmg, false, "vortex", &mut events);
                    hit_shake += SHAKE_HIT_IMPULSE;
                    if state.enemies[i].hp <= 0 {
                        kills.push(eid);
                    }
                }
            }
        }
        let chains = state.runtime.enable_powerup_edges;
        for eid in kills {
            kill_enemy_by_id(state, eid, false, chains, &mut events);
        }
    }

    // Traps
    let player_radius = state.player_radius();
    let mut ti = 0;
    while ti < state.traps.len() {
        state.traps[ti].t += enemy_dt;
        state.traps[ti].ttl -= enemy_dt;
        let kind = state.traps[ti].kind.as_str();
        // Timed one-shot detonation traps (spore_pod, nexus_stake) explode as soon as armed_delay finishes.
        if matches!(kind, "spore_pod" | "nexus_stake")
            && state.traps[ti].t >= state.traps[ti].armed_delay
        {
            let tr = state.traps.swap_remove(ti);
            let hit_r = tr.radius + player_radius;
            let color = if tr.kind == "nexus_stake" {
                [255, 95, 165]
            } else {
                [195, 240, 110]
            };
            events.push(SimEvent::Shockwave {
                pos: tr.pos,
                color,
                max_radius: tr.radius,
                ttl: 0.28,
            });
            events.push(SimEvent::Audio {
                clip: "explode",
                volume: 0.65,
                pitch_jitter: 0.06,
                min_gap: 0.04,
            });
            if tr.damage > 0 && dist_sq(tr.pos, state.player.pos) <= hit_r * hit_r {
                damage_player(state, tr.damage, "floor trap", PLAYER_HIT_GRACE_SECONDS);
            }
            continue;
        }
        if state.traps[ti].ttl <= 0.0 {
            state.traps.swap_remove(ti);
            continue;
        }
        if state.traps[ti].kind == "meteor"
            && state.traps[ti].t >= state.traps[ti].armed_delay
            && !state.traps[ti].landed
        {
            state.traps[ti].landed = true;
            events.push(SimEvent::AudioCue("meteor_impact"));
        }
        if state.traps[ti].damage > 0 && state.traps[ti].t >= state.traps[ti].armed_delay {
            let hit_r = state.traps[ti].radius + player_radius;
            if dist_sq(state.traps[ti].pos, state.player.pos) <= hit_r * hit_r {
                let dmg = state.traps[ti].damage;
                let persistent = match state.traps[ti].kind.as_str() {
                    "molten_pool" => Some("molten pool"),
                    "acid_pool" => Some("acid pool"),
                    "fire_trail" => Some("fire trail"),
                    _ => None,
                };
                if let Some(name) = persistent {
                    // Persistent area hazard: damages player on grace without disappearing.
                    damage_player(state, dmg, name, PLAYER_HIT_GRACE_SECONDS);
                    ti += 1;
                    continue;
                }
                state.traps.swap_remove(ti);
                damage_player(state, dmg, "floor trap", PLAYER_HIT_GRACE_SECONDS);
                continue;
            }
        }
        ti += 1;
    }

    // Thunder lines
    let mut thi = 0;
    while thi < state.thunders.len() {
        let th = &mut state.thunders[thi];
        th.t += enemy_dt;
        if th.t >= th.warn && !th.hit_done {
            let hit_r = th.thickness * 0.6 + player_radius * 0.35;
            if point_segment_distance_sq(state.player.pos, th.start, th.end) <= hit_r * hit_r {
                th.hit_done = true;
                let dmg = th.damage;
                let start = th.start;
                let end = th.end;
                let color = th.color;
                damage_player(state, dmg, "thunder line", PLAYER_HIT_GRACE_SECONDS);
                events.push(SimEvent::LaserBeamFx { start, end, color });
            }
        }
        if state.thunders[thi].t >= state.thunders[thi].warn + state.thunders[thi].ttl {
            state.thunders.swap_remove(thi);
        } else {
            thi += 1;
        }
    }

    // Arena events
    if let Some(mut ev) = state.arena_event.take() {
        let mut enemy_shields: Vec<(u64, Vec2, &mut i32)> = state
            .enemies
            .iter_mut()
            .filter(|e| !e.is_dead && e.hp > 0)
            .map(|e| (e.id, e.pos, &mut e.shield))
            .collect();
        let outcome = update_arena_event(&mut ev, dt, state.player.pos, &mut enemy_shields);
        drop(enemy_shields);
        if outcome.flare_sweep_started {
            events.push(SimEvent::AudioCue("flare_sweep"));
        }
        for impact_pos in outcome.meteor_impacts {
            events.push(SimEvent::AudioCue("meteor_impact"));
            events.push(SimEvent::Shockwave {
                pos: impact_pos,
                color: [255, 165, 95],
                max_radius: crate::sim::config::EVENT_METEOR_RADIUS * 1.4,
                ttl: 0.3,
            });
        }
        for (enemy_id, damage) in outcome.enemy_hits {
            let Some(idx) = state.enemies.iter().position(|enemy| enemy.id == enemy_id) else {
                continue;
            };
            let pos = state.enemies[idx].pos;
            damage_enemy_idx(state, idx, damage, false, "arena event", &mut events);
            events.push(SimEvent::HitParticles {
                pos,
                color: [255, 165, 95],
            });
            if state.enemies.get(idx).is_some_and(|enemy| enemy.hp <= 0) {
                kill_enemy_by_id(state, enemy_id, true, false, &mut events);
            }
        }
        if outcome.damage_player_amount > 0 {
            damage_player(
                state,
                outcome.damage_player_amount,
                "arena event",
                PLAYER_HIT_GRACE_SECONDS,
            );
        }
        if ev.active() {
            state.arena_event = Some(ev);
        }
    }

    // Donut arena signature mechanic: periodic center-pit repulse pulse (zero player damage)
    if state.map_type == crate::sim::config::MAP_DONUT {
        let phase = state.arena_mechanic_timer.rem_euclid(DONUT_PULSE_INTERVAL);
        let warn_at = DONUT_PULSE_INTERVAL - DONUT_PULSE_WARN;
        if phase >= warn_at && !state.donut_pulse_warned {
            state.donut_pulse_warned = true;
            events.push(SimEvent::AudioCue("event_warn"));
        } else if phase < warn_at && state.donut_pulse_warned {
            state.donut_pulse_warned = false;
            let pulse_r = state.room_radius * 0.82;
            events.push(SimEvent::ArenaPulse {
                pos: Vec2::ZERO,
                radius: pulse_r,
                color: [110, 232, 255],
            });
            events.push(SimEvent::Shockwave {
                pos: Vec2::ZERO,
                color: [110, 232, 255],
                max_radius: pulse_r,
                ttl: 0.48,
            });
            for e in &mut state.enemies {
                if !e.is_dead && e.hp > 0 && !e.is_boss() {
                    let d = e.pos.length();
                    if d > 1e-3 && d <= pulse_r {
                        e.pos = clamp_entity_to_map(
                            e.pos + (e.pos / d) * 65.0,
                            state.room_radius,
                            e.radius + 8.0,
                            &state.map_type,
                        );
                    }
                }
            }
            for p in &mut state.projectiles {
                if p.owner == "enemy" && p.pos.length() <= pulse_r {
                    let spd = p.vel.length();
                    if spd < 320.0 && p.pos.length_squared() > 1.0 {
                        p.vel = p.pos.normalized() * spd.max(240.0);
                    }
                }
            }
        }
    }

    // Mid-wave interactive risk/reward objective
    if let Some(mut obj) = state.objective.take() {
        let outcome = step_objective(
            &mut obj,
            dt,
            state.player.pos,
            state.room_radius,
            &state.map_type,
        );
        match outcome {
            ObjectiveStepOutcome::CaptureCompleted(pos) => {
                grant_xp(state, CAPTURE_RING_XP, &mut events);
                charge_ultra_capacitor(state, ULTRA_CHARGE_RING, &mut events);
                restore_reward_shield(state, 20, &mut events);
                state.score.combo = (state.score.combo + 2.0).min(crate::sim::score::COMBO_MAX);
                state.score.best_combo = state.score.best_combo.max(state.score.combo);
                state.score.combo_timer = 0.0;
                let reward = crate::sim::items::SCRAP_OBJECTIVE + state.wave / 2;
                crate::sim::items::pay(state, reward as f32, pos, &mut events);
                events.push(SimEvent::ObjectiveCompleted {
                    pos,
                    label: "RING OVERCHARGED!",
                });
                events.push(SimEvent::Shockwave {
                    pos,
                    color: [110, 245, 210],
                    max_radius: 140.0,
                    ttl: 0.42,
                });
                events.push(SimEvent::AudioCue("pickup_rare"));
                events.push(SimEvent::Popup {
                    pos,
                    text: format!("+{CAPTURE_RING_XP} XP  ULTRA CHARGE"),
                    color: [115, 250, 215],
                    big: true,
                });
                state.add_shake(7.0, None);
            }
            ObjectiveStepOutcome::CaptureExpired(_)
            | ObjectiveStepOutcome::DroneEscaped(Vec2 { .. }) => {
                events.push(SimEvent::Popup {
                    pos: obj.pos(),
                    text: "OBJECTIVE LOST".to_string(),
                    color: [195, 165, 165],
                    big: false,
                });
            }
            ObjectiveStepOutcome::None => {
                state.objective = Some(obj);
            }
        }
    }

    // Player movement (dash vs drift/direct steering)
    let old_pos = state.player.pos;
    let mut dash_ended = false;
    if state.player.is_dashing {
        state.player.pos += state.player.dash_direction * (state.player.dash_speed * dt);
        state.player.dash_timer -= dt;
        if state.player.dash_timer <= 0.0 {
            state.player.is_dashing = false;
            dash_ended = true;
        }
    } else {
        let moving = input.move_dir.length_squared() > 1e-12;
        let desired_vel = if moving {
            let nd = input.move_dir.normalized();
            let mut spd = state.effective_player_speed();
            if is_boosting {
                spd *= BOOST_SPEED_MULT;
                events.push(SimEvent::BoostFlame {
                    pos: state.player.pos,
                    dir: nd,
                });
                events.push(SimEvent::ScreenFlashBoost(0.18));
            }
            events.push(SimEvent::StepDust {
                pos: state.player.pos,
                dir: nd,
            });
            nd * (spd * input.move_dir.length().min(1.0))
        } else {
            Vec2::ZERO
        };
        let next_vel = steer_velocity(state.player.move_vel, desired_vel, dt, &state.rules);
        state.player.move_vel = next_vel;
        state.player.pos += next_vel * dt;

        // Eclipse Archon Totality gravity pull (escapable; dash ignores gravity cleanly).
        for gf in &state.gravity_fields {
            if gf.warn_left <= 0.0 && gf.pull_strength > 0.0 {
                let to_center = gf.center - state.player.pos;
                let d = to_center.length();
                if d > 36.0 {
                    state.player.pos += (to_center / d) * (gf.pull_strength * enemy_dt);
                }
            }
        }
    }

    state.shield_regen_carry = tick_shield_regen(
        &mut state.player.shield,
        state.shield_regen_carry,
        dt,
        &state.rules,
        crate::sim::config::SHIELD_MAX,
    );

    let p_pad = player_radius * 2.0 + 4.0;
    state.player.pos =
        clamp_entity_to_map(state.player.pos, state.room_radius, p_pad, &state.map_type);
    if state.runtime.enable_obstacles && !state.obstacles.is_empty() {
        state.player.pos =
            resolve_circle_obstacles(state.player.pos, player_radius, &state.obstacles, 2);
        state.player.pos =
            clamp_entity_to_map(state.player.pos, state.room_radius, p_pad, &state.map_type);
    }

    if crate::sim::dodge::update_perfect_dodge(state, old_pos, &mut events) {
        crate::sim::families::on_perfect_dodge(state, &mut events);
        charge_ultra_capacitor(
            state,
            crate::sim::dodge::PERFECT_DODGE_ULTRA_CHARGE,
            &mut events,
        );
    }

    // Ocular Abyss Containment Cage: constrains ONLY player movement; player shots pass freely through.
    // It never drags in a player who is already out, and a dash through the wall breaks free.
    for cage in &mut state.arena_cages {
        if cage.warn_left <= 0.0 && !cage.escaped {
            if (old_pos - cage.center).length() > cage.current_radius + player_radius {
                cage.escaped = true;
                continue;
            }
            let max_r = (cage.current_radius - player_radius - 2.0).max(40.0);
            let offset = state.player.pos - cage.center;
            let d = offset.length();
            if d > max_r && state.player.is_dashing {
                cage.escaped = true;
                events.push(SimEvent::Popup {
                    pos: state.player.pos,
                    text: "BREAKOUT".to_string(),
                    color: [175, 235, 255],
                    big: true,
                });
                events.push(SimEvent::Shockwave {
                    pos: state.player.pos,
                    color: [155, 118, 255],
                    max_radius: 70.0,
                    ttl: 0.3,
                });
                events.push(SimEvent::AudioCue("reflect"));
            } else if d > max_r && d > 1e-4 {
                state.player.pos = clamp_entity_to_map(
                    cage.center + (offset / d) * max_r,
                    state.room_radius,
                    p_pad,
                    &state.map_type,
                );
            }
        }
    }

    if dash_ended && state.runtime.enable_echo {
        let echo_p = spawn_echo_projectile(
            state.player.pos,
            state.player.dash_direction,
            state.effective_player_damage(),
        );
        state.projectiles.push(echo_p);
        state.echo_rings.push(EchoRing {
            pos: state.player.pos,
            started_at: state.time,
            ttl: ECHO_RING_SECONDS,
        });
        events.push(SimEvent::Shockwave {
            pos: state.player.pos,
            color: ECHO_COLOR,
            max_radius: ECHO_RING_RADIUS,
            ttl: ECHO_RING_SECONDS,
        });
    }
    if dash_ended {
        trigger_static_wake(state, &mut events);
        trigger_phase_shard(state, &mut events);
    }
    state
        .echo_rings
        .retain(|ring| state.time - ring.started_at < ring.ttl);

    let player_vel = if dt > 1e-6 {
        (state.player.pos - old_pos) * (1.0 / dt)
    } else {
        Vec2::ZERO
    };
    let mut mem = state.perception_mem;
    let perception = build_perception(state, &mut mem, input, player_vel, dash_ended, enemy_dt);
    state.perception_mem = mem;

    if state.runtime.enable_afterburn || crate::sim::ships::leaves_fire(state) {
        if state.player.is_dashing {
            state.afterburn.maybe_drop(state.player.pos, state.time);
        }
        state.afterburn.prune(state.time);
    }

    // Weapon shooting
    let weapon = state.player.current_weapon.clone();
    if state.player.recoil > 0.0 {
        state.player.recoil = (state.player.recoil - weapon.recoil_recover * dt).max(0.0);
    }
    if (state.auto_shoot || input.fire_held) && state.time >= state.player.next_shot_time {
        let laser_active = state.time < state.player.laser_until;
        let mut weapon_cd = if laser_active {
            crate::sim::config::LASER_FIRE_INTERVAL
        } else {
            get_effective_fire_rate(&weapon, state.effective_player_fire_rate())
        };
        if !laser_active && weapon.cadence_jitter > 0.0 {
            let j = state
                .rng
                .range_f32(1.0 - weapon.cadence_jitter, 1.0 + weapon.cadence_jitter);
            weapon_cd *= j;
        }
        if !laser_active {
            weapon_cd = weapon_cd.max(crate::sim::weapons::weapon_min_cooldown(&weapon));
        }
        let mut aim = (input.aim_world - state.player.pos).normalized();
        if aim.length_squared() <= 1e-12 {
            aim = Vec2::new(1.0, 0.0);
        }
        let muzzle_offset = if !laser_active && weapon.projectile_type == "mortar" {
            40.0
        } else {
            10.0
        };
        let muzzle = state.player.pos + aim * muzzle_offset;
        if laser_active {
            let beam_len = state.room_radius * 1.6;
            let mut end = muzzle + aim * beam_len;
            let blocked = bulwark::beam_block(&state.enemies, muzzle, end);
            if let Some((_, at)) = blocked {
                end = at;
            }
            let dmg = ((state.effective_player_damage() as f32) * 0.9) as i32 + 14;
            let bid = state.alloc_id();
            let beam = LaserBeam::new(muzzle, end, dmg, 20.0, 0.08, 0.0, [255, 255, 160], "player")
                .with_id(bid);
            events.push(SimEvent::LaserBeamFx {
                start: muzzle,
                end,
                color: beam.color,
            });
            state.lasers.push(beam);
            events.push(SimEvent::Audio {
                clip: "laser_charge",
                volume: 0.4,
                pitch_jitter: 0.0,
                min_gap: 0.1,
            });
            let hit_ids: Vec<u64> = state
                .enemies
                .iter()
                .filter(|e| !e.is_dead && e.hp > 0)
                .filter(|e| {
                    let r = 10.0 + SimState::enemy_radius_of(&e.behavior);
                    point_segment_distance_sq(e.pos, muzzle, end) <= r * r
                })
                .map(|e| e.id)
                .collect();
            let chains = state.runtime.enable_powerup_edges;
            if let Some((shield, at)) = blocked {
                bulwark::damage(state, shield, dmg, at, &mut events);
            }
            for eid in hit_ids {
                if let Some(idx) = state.enemies.iter().position(|e| e.id == eid) {
                    damage_enemy_idx(state, idx, dmg, false, "laser pickup", &mut events);
                    hit_shake += SHAKE_HIT_IMPULSE;
                    if state.enemies[idx].hp <= 0 {
                        kill_enemy_by_id(state, eid, false, chains, &mut events);
                    }
                }
            }
        } else {
            state.player.recoil = (state.player.recoil + weapon.recoil_kick).min(weapon.recoil_max);
            let crit_cb = state.effective_crit_chance();
            let crit_mb = state.effective_crit_mult() + state.crit_overflow(&weapon);
            let eff_dmg = state.effective_player_damage();
            // Shots use the exact power, so small upgrades are not lost to whole-number rounding.
            let exact = state.player_power() / eff_dmg.max(1) as f32
                * state.gun_mult(&weapon);
            let twin_stacks = state.mutations.stacks_of("twin_barrels") as usize;
            let spd_mult = state.current_archetype().projectile_speed_mult
                * state.items.stats.value(Stat::ProjectileSpeed);
            let extra_pierce = state.current_archetype().base_pierce
                + state.mutations.extra_pierce()
                + state.score.overdrive_tier().extra_pierce();
            let mut shots = spawn_player_projectiles(
                muzzle,
                aim,
                &weapon,
                eff_dmg,
                exact,
                state.player.recoil,
                crit_cb,
                crit_mb,
                &mut state.rng,
            );
            if twin_stacks > 0 && weapon.projectile_type != "mortar" && !shots.is_empty() {
                let template = shots[0].clone();
                let base_ang = template.vel.y.atan2(template.vel.x);
                let base_spd = template.vel.length();
                for s in 1..=twin_stacks {
                    let sign = if s % 2 == 1 { 1.0 } else { -1.0 };
                    let mag = 0.095 * (((s + 1) / 2) as f32);
                    let ang = base_ang + sign * mag;
                    let mut extra = template.clone();
                    extra.vel = Vec2::new(ang.cos(), ang.sin()) * base_spd;
                    extra.damage = ((extra.damage as f32) * TWIN_DAMAGE).round().max(1.0) as i32;
                    shots.push(extra);
                }
            }
            for shot in &mut shots {
                shot.vel *= spd_mult;
                shot.pierce_left += extra_pierce;
            }
            crate::sim::evolution::on_player_shots(state, muzzle, aim, &mut shots, &mut events);
            if weapon.projectile_type == "mortar" {
                let landing = mortar_landing_target(
                    state.player.pos,
                    input.aim_world,
                    aim,
                    state.room_radius,
                    &state.map_type,
                );
                let landing_delta = landing - muzzle;
                let flight_dir = if landing_delta.length_squared() > 1e-8 {
                    landing_delta.normalized()
                } else {
                    aim
                };
                let speed = weapon.projectile_speed.max(1.0);
                let flight_time = landing_delta.length() / speed;
                for shot in &mut shots {
                    if shot.projectile_type == "mortar" {
                        shot.vel = flight_dir * speed;
                        shot.ttl = flight_time;
                        shot.flight_duration = flight_time;
                    }
                }
            }
            state.projectiles.extend(shots);
            events.push(SimEvent::Audio {
                clip: shot_sfx_for_weapon(&weapon.name),
                volume: 0.45,
                pitch_jitter: 0.04,
                min_gap: 0.03,
            });
        }
        events.push(SimEvent::MuzzleFlash {
            pos: muzzle,
            dir: aim,
        });
        state.player.last_shot = state.time;
        state.player.next_shot_time = state.time + weapon_cd;
    }

    if state.auto_shoot || input.fire_held {
        let aim = (input.aim_world - state.player.pos).normalized();
        if aim.length_squared() > 0.5 {
            crate::sim::families::second_gun(state, aim, dt);
        }
    }

    // Drone companion
    let enemy_alive_snaps: Vec<(Vec2, bool)> = state
        .enemies
        .iter()
        .map(|e| (e.pos, !e.is_dead && e.hp > 0))
        .collect();
    let eff_dmg = (state.player_power() * state.families.power(Tag::Fortune)).round() as i32;
    let crit_cb = state.effective_crit_chance();
    let crit_mb = state.effective_crit_mult();
    if let Some(shot) = update_drone(
        &mut state.drone,
        state.player.pos,
        eff_dmg,
        1.0,
        crit_cb,
        crit_mb,
        state.player.drone_until,
        state.time,
        dt,
        &enemy_alive_snaps,
        &mut state.rng,
    ) {
        state.projectiles.extend(shot.projectiles);
        events.push(SimEvent::MuzzleFlash {
            pos: shot.muzzle,
            dir: shot.aim,
        });
        events.push(SimEvent::AudioCue("drone_fire"));
    }

    // Permanent Wingman Pod mutation escort
    if let (Some(wpos), Some(interval)) = (
        state.mutations.wingman_world_pos(state.player.pos),
        state.mutations.wingman_fire_interval(),
    ) {
        if state.mutations.wingman_cd <= 0.0 {
            let mut best: Option<(Vec2, f32)> = None;
            for e in &state.enemies {
                if !e.is_dead && e.hp > 0 {
                    let d2 = dist_sq(wpos, e.pos);
                    if d2 <= 420.0 * 420.0 && best.map_or(true, |b| d2 < b.1) {
                        best = Some((e.pos, d2));
                    }
                }
            }
            if let Some(ArenaObjective::LootDrone(ref d)) = state.objective {
                let d2 = dist_sq(wpos, d.pos);
                if d2 <= 420.0 * 420.0 && best.map_or(true, |b| d2 < b.1) {
                    best = Some((d.pos, d2));
                }
            }
            if let Some((target_pos, _)) = best {
                let dir = (target_pos - wpos).normalized();
                let s = state.mutations.stacks_of("mini_drone").min(3) as usize;
                let dmg = state.effect_damage(Tag::Fortune, WINGMAN_SECONDS[s]).max(3);
                let mut p = Projectile::new(wpos, dir * 560.0, dmg, 1.1, "player", "bolt");
                p.weapon_name = "wingman".to_string();
                p.homing_left = 0.7;
                state.projectiles.push(p);
                state.mutations.wingman_cd = interval;
            }
        }
    }

    // Orbital Blades mutation: slice nearby foes & vaporize small enemy bullets
    let blade_positions = state.mutations.orbit_blade_positions(state.player.pos);
    if !blade_positions.is_empty() {
        let blade_r = 18.0;
        let blade_r2 = blade_r * blade_r;
        state.projectiles.retain(|p| {
            if p.owner != "enemy" || matches!(p.projectile_type.as_str(), "bomb" | "mortar") {
                return true;
            }
            if p.vel.length() > 620.0 {
                return true;
            }
            !blade_positions
                .iter()
                .any(|&bp| dist_sq(bp, p.pos) <= blade_r2)
        });
        let blades = state.mutations.stacks_of("orbit_blades").min(3) as usize;
        let blade_dmg = state.effect_damage(Tag::Swift, BLADE_SECONDS[blades]).max(6);
        let hit_ids: Vec<u64> = state
            .enemies
            .iter()
            .filter(|e| {
                !e.is_dead
                    && e.hp > 0
                    && !state.mutations.blade_hit_cds.contains_key(&e.id)
                    && blade_positions
                        .iter()
                        .any(|&bp| dist_sq(bp, e.pos) <= (e.radius + blade_r).powi(2))
            })
            .map(|e| e.id)
            .collect();
        for eid in hit_ids {
            state.mutations.blade_hit_cds.insert(eid, 0.42);
            if let Some(ei) = state.enemies.iter().position(|e| e.id == eid) {
                let epos = state.enemies[ei].pos;
                damage_enemy_idx(state, ei, blade_dmg, false, "orbital blade", &mut events);
                events.push(SimEvent::HitParticles {
                    pos: epos,
                    color: [165, 255, 150],
                });
                if state.enemies.get(ei).is_some_and(|e| e.hp <= 0) {
                    kill_enemy_by_id(state, eid, true, false, &mut events);
                }
            }
        }
        let drone_sliced = match &mut state.objective {
            Some(ArenaObjective::LootDrone(d))
                if blade_positions
                    .iter()
                    .any(|&bp| dist_sq(bp, d.pos) <= (d.radius + blade_r).powi(2)) =>
            {
                d.hp -= blade_dmg;
                d.hit_flash = 0.1;
                (d.hp <= 0).then_some(d.pos)
            }
            _ => None,
        };
        if let Some(dpos) = drone_sliced {
            state.objective = None;
            complete_loot_drone(state, dpos, &mut events);
        }
    }

    crate::sim::evolution::tick(state, dt, &mut events);
    crate::sim::families::tick(state, dt, &mut events);

    // Repulsor tick
    if state.repulsor.poll_ready(state.time) {
        trigger_repulsor_shockwave(state, &mut events);
    }
    state.repulsor.prune(state.time);

    // Update enemies individually, then batch-steer formation in parallel
    for enemy in state.enemies.iter_mut().filter(|e| !e.is_dead && e.hp > 0) {
        assign_run_keys(enemy, &mut state.enemy_spawn_count);
    }
    let live_snap: Vec<(u64, Vec2, Vec2, bool)> = state
        .enemies
        .iter()
        .filter(|e| !e.is_dead && e.hp > 0)
        .map(|e| (e.id, e.pos, e.vel, e.behavior == "swarm"))
        .collect();
    let swarm_snaps: Vec<(u64, Vec2, Vec2, usize)> = state
        .enemies
        .iter()
        .filter(|e| !e.is_dead && e.hp > 0 && e.behavior == "swarm")
        .map(|e| (e.id, e.pos, e.vel, swarm_formation_key(e).0))
        .collect();
    if swarm_snaps.is_empty() {
        state.swarm_brain = None;
    }
    let spawn_snaps: Vec<(u64, Vec2, f32)> = state
        .enemies
        .iter()
        .filter(|e| !e.is_dead && e.hp > 0)
        .map(|e| (e.id, e.pos, e.radius))
        .collect();
    let total_live_enemies = live_snap.len();
    let non_boss_count = state
        .enemies
        .iter()
        .filter(|e| !e.is_dead && e.hp > 0 && !e.is_boss())
        .count();
    let boss_present = state
        .enemies
        .iter()
        .any(|e| !e.is_dead && e.hp > 0 && e.is_boss());
    let non_boss_spawn_cap = state
        .max_enemies
        .saturating_add(if boss_present { 4 } else { 0 });
    let reserved_boss_spawn_slots: usize = state
        .enemies
        .iter()
        .filter(|e| {
            !e.is_dead
                && e.hp > 0
                && e.is_boss()
                && matches!(
                    e.ai.sub_state,
                    EnemySubState::QueenBroodTelegraph | EnemySubState::QueenSwarmTelegraph
                )
        })
        .map(|e| e.ai.summon_target_count as usize)
        .sum();
    let regular_non_boss_spawn_cap = non_boss_spawn_cap.saturating_sub(reserved_boss_spawn_slots);
    let egg_sac_count = state
        .enemies
        .iter()
        .filter(|e| !e.is_dead && e.hp > 0 && e.behavior == "egg_sac")
        .count();

    let skill = ai_skill(&state.difficulty, state.wave);
    let squad = evaluate_squad_tactics(
        &state.enemies,
        &perception,
        &mut state.squad_tactics,
        state.room_radius,
        &state.map_type,
        enemy_dt,
    );
    let mut queued_spawns = Vec::new();
    let mut phase_rewards: Vec<Vec2> = Vec::new();
    let mut director = AttackDirector::new(
        &state.enemies,
        perception.breathing_room_left,
        skill.coordination,
    );
    let enemy_count = state.enemies.len();
    let mut intents: Vec<Option<MoveIntent>> = vec![None; enemy_count];
    for idx in 0..enemy_count {
        if state.enemies[idx].is_dead || state.enemies[idx].hp <= 0 {
            continue;
        }
        if state.enemies[idx].is_stunned(state.time) {
            continue;
        }
        state.enemies[idx].prev_pos = state.enemies[idx].pos;
        state.enemies[idx].t += enemy_dt;
        if state.enemies[idx].seed == 0.0 {
            state.enemies[idx].seed = state.rng.range_f32(0.0, TAU);
        }
        assign_run_keys(&mut state.enemies[idx], &mut state.enemy_spawn_count);

        let shots_before = state.projectiles.len();
        let is_boss = state.enemies[idx].is_boss();

        let mut bctx = BehaviorContext {
            player_pos: perception.player_pos,
            player_vel: perception.smoothed_vel,
            dt: enemy_dt,
            enemy_time: state.enemy_time,
            wave: state.wave,
            room_radius: state.room_radius,
            map_type: &state.map_type,
            next_id: &mut state.next_entity_id,
            rng: &mut state.rng,
            enemy_snaps: &live_snap,
            swarm_snaps: &swarm_snaps,
            spawn_snaps: &spawn_snaps,
            live_non_boss_count: non_boss_count,
            non_boss_spawn_cap: if is_boss {
                non_boss_spawn_cap
            } else {
                regular_non_boss_spawn_cap
            },
            obstacles: if state.runtime.enable_obstacles {
                &state.obstacles
            } else {
                &[]
            },
            projectiles: &mut state.projectiles,
            traps: &mut state.traps,
            lasers: &mut state.lasers,
            arena_cages: &mut state.arena_cages,
            boss_meteors: &mut state.boss_meteors,
            shock_rings: &mut state.shock_rings,
            phalanx_spears: &mut state.phalanx_spears,
            refraction_nodes: &mut state.refraction_nodes,
            gravity_fields: &mut state.gravity_fields,
            swarm_brain: &mut state.swarm_brain,
            queued_spawns: &mut queued_spawns,
        };

        if is_boss {
            let prev_sub_state = state.enemies[idx].ai.sub_state;
            let from_pos = state.enemies[idx].pos;
            let was_casting = state.enemies[idx].ai.signature.is_some();
            let boss_transition = update_boss_enemy(
                &mut state.enemies[idx],
                &mut bctx,
                &perception,
                &skill,
                &state.difficulty,
                state.max_enemies,
                total_live_enemies,
                non_boss_count,
                egg_sac_count,
                &mut state.thunders,
            );
            if prev_sub_state == EnemySubState::ThunderTeleportOut
                && state.enemies[idx].ai.sub_state == EnemySubState::ThunderTeleportIn
            {
                events.push(SimEvent::BossTeleport {
                    from: from_pos,
                    to: state.enemies[idx].pos,
                    color: enemy_color(
                        &state.enemies[idx].behavior,
                        state.runtime.colorblind_palette,
                    ),
                });
            }
            if !was_casting && state.enemies[idx].ai.signature.is_some() {
                let boss = &state.enemies[idx];
                let name = crate::sim::signature::signature_name(&boss.behavior);
                let color = enemy_color(&boss.behavior, state.runtime.colorblind_palette);
                events.push(SimEvent::BossSignature {
                    pos: boss.pos,
                    name,
                    color,
                });
                events.push(SimEvent::Banner {
                    title: name.to_string(),
                    subtitle: "SIGNATURE ATTACK  -  FIND THE OPENING".to_string(),
                    color,
                    duration: 1.8,
                });
                events.push(SimEvent::AudioCue("signature_cast"));
            }
            let phase_after = boss_transition.phase;
            if boss_transition.phase_changed && phase_after > boss_transition.previous_phase {
                phase_rewards.push(state.enemies[idx].pos);
            }
            if boss_transition.phase_changed && boss_transition.rage_banner.is_none() {
                let behavior = state.enemies[idx].behavior.clone();
                let phase_title = match phase_after {
                    1 => "PHASE II",
                    _ => "PHASE III",
                };
                events.push(SimEvent::Banner {
                    title: phase_title.to_string(),
                    subtitle: format!("{}  -  ATTACK PATTERN SHIFT", boss_title(&behavior)),
                    color: enemy_color(&behavior, state.runtime.colorblind_palette),
                    duration: 1.8,
                });
                events.push(SimEvent::Audio {
                    clip: "boss_warn",
                    volume: 0.62,
                    pitch_jitter: 0.02,
                    min_gap: 0.6,
                });
            }
            if let Some(banner) = boss_transition.rage_banner {
                // Rage starts at 35% HP and phase III at 33%. A hit can cross
                // both thresholds in one frame, so carry the pattern shift on
                // the rage banner instead of silently dropping that cue.
                let subtitle = if boss_transition.phase_changed {
                    let phase_label = if phase_after >= 2 {
                        "PHASE III"
                    } else {
                        "PHASE II"
                    };
                    format!(
                        "{}  -  {} PATTERN  -  ATTACKS QUICKEN",
                        boss_title(&state.enemies[idx].behavior),
                        phase_label
                    )
                } else {
                    banner.subtitle
                };
                events.push(SimEvent::Banner {
                    title: banner.title.to_string(),
                    subtitle,
                    color: banner.color,
                    duration: crate::sim::config::RAGE_BANNER_DURATION,
                });
                events.push(SimEvent::AudioCue("rage_warn"));
            }
        } else {
            let intent = update_regular_behavior(
                idx,
                &mut state.enemies[idx],
                &mut bctx,
                &perception,
                &skill,
                &squad,
                &mut director,
            );
            intents[idx] = Some(intent);
        }

        if state.projectiles.len() > shots_before {
            shape_enemy_volley(&mut state.projectiles, shots_before, &state.rules);
        }
    }

    for pos in phase_rewards {
        crate::sim::level::drop_phase_reward(state, pos);
    }

    director.resolve(
        &mut state.enemies,
        &mut state.director,
        state.enemy_time,
        enemy_dt,
        perception.breathing_room_left,
        skill.coordination,
    );
    commit_granted_attacks(
        &mut state.enemies,
        &mut intents,
        &mut state.lasers,
        &mut state.next_entity_id,
        &mut state.rng,
        &perception,
        &skill,
        &squad,
        state.wave,
        state.room_radius,
        &state.map_type,
    );

    let boss_present = state
        .enemies
        .iter()
        .any(|e| !e.is_dead && e.hp > 0 && e.is_boss());
    let spawn_cap = state
        .max_enemies
        .saturating_add(if boss_present { 4 } else { 0 });
    let mut live_non_boss = state
        .enemies
        .iter()
        .filter(|e| !e.is_dead && e.hp > 0 && !e.is_boss())
        .count();
    for mut child in queued_spawns {
        if !child.is_boss() && live_non_boss >= spawn_cap {
            continue;
        }
        if child.behavior == "swarm" && !child.is_boss() {
            let (hp, speed, atk_mult) = enemy_stats("swarm", state.wave, &state.difficulty);
            child.hp = hp;
            child.max_hp = hp;
            child.speed = speed * state.rules.enemy_speed_mult;
            child.ai.attack_mult = atk_mult;
        } else {
            if child.behavior == "egg_sac" {
                child.ai.max_hatch_timer = child.ai.hatch_timer.max(0.1);
            }
            child.speed *= state.rules.enemy_speed_mult;
        }
        child.pos = clamp_entity_to_map(
            child.pos,
            state.room_radius,
            child.radius + 6.0,
            &state.map_type,
        );
        let deep = victory::current_mult(state);
        victory::harden(&mut child, deep);
        assign_run_keys(&mut child, &mut state.enemy_spawn_count);
        if !child.is_boss() {
            live_non_boss += 1;
        }
        state.enemies.push(child);
    }
    intents.resize(state.enemies.len(), None);

    // Squads hand out posts, then one pass moves everybody.
    let posts = plan_posts(
        &mut state.enemies,
        &mut state.squads,
        &perception,
        &skill,
        state.wave,
        state.room_radius,
        &state.map_type,
        state.enemy_time,
        enemy_dt,
    );
    locomotion::integrate_batch(
        &mut state.enemies,
        &intents,
        &posts,
        &skill,
        state.room_radius,
        &state.map_type,
        enemy_dt,
        state.time,
    );
    dodge_imminent_meteor_zones(state, enemy_dt);
    locomotion::resolve_enemy_body_overlaps(
        &mut state.enemies,
        state.room_radius,
        &state.map_type,
        state.time,
        enemy_dt,
    );
    // Cryo Rounds: chilled enemies cover less of this step's ground. Blinks and leaps are left alone.
    let slow = CHILL_SLOW[state.mutations.stacks_of("cryo_rounds").min(3) as usize];
    for e in state.enemies.iter_mut() {
        let moved = e.pos - e.prev_pos;
        if slow > 0.0 && !e.is_boss() && e.is_chilled(state.time) && moved.length_squared() < 900.0 {
            e.pos = e.prev_pos + moved * (1.0 - slow);
        }
    }

    if let Some(dir) = bulwark::tick(state, enemy_dt, &mut events) {
        if state.player.invincibility_timer <= 0.0 {
            let damage = (14 + state.wave / 3).min(22);
            // Ordinary grace: the shove already puts space between them.
            damage_player(state, damage, "sentinel bash", PLAYER_HIT_GRACE_SECONDS);
            bulwark::shove(state, dir, player_radius * 2.0 + 4.0);
        }
    }

    for hit in threats::tick(state, enemy_dt, &mut events) {
        damage_player(state, hit.amount, hit.source, PLAYER_HIT_GRACE_SECONDS);
    }

    // Clamp enemies + obstacle resolve + player-enemy contact checks
    let p_pad = player_radius * 2.0 + 4.0;
    let live_ids: Vec<u64> = state
        .enemies
        .iter()
        .filter(|e| !e.is_dead && e.hp > 0)
        .map(|e| e.id)
        .collect();
    for eid in live_ids {
        let Some(idx) = state.enemies.iter().position(|e| e.id == eid) else {
            continue;
        };
        // A leaping Juggernaut is overhead until it lands.
        let airborne = state.enemies[idx].ai.sub_state == EnemySubState::BruteLeap
            || state.enemies[idx].is_buried();
        let rad = state.enemies[idx].radius;
        let enemy_pad = rad + 6.0;
        state.enemies[idx].pos = clamp_entity_to_map(
            state.enemies[idx].pos,
            state.room_radius,
            enemy_pad,
            &state.map_type,
        );
        if state.runtime.enable_obstacles && !state.obstacles.is_empty() {
            state.enemies[idx].pos =
                resolve_circle_obstacles(state.enemies[idx].pos, rad, &state.obstacles, 2);
            state.enemies[idx].pos = clamp_entity_to_map(
                state.enemies[idx].pos,
                state.room_radius,
                enemy_pad,
                &state.map_type,
            );
        }

        let epos = state.enemies[idx].pos;
        let hit_r = rad + player_radius;
        let d2 = dist_sq(epos, state.player.pos);
        if !airborne && d2 <= hit_r * hit_r {
            let is_boss = state.enemies[idx].is_boss();
            let stunned = state.enemies[idx].is_stunned(state.time);
            if state.player.is_boosting {
                let ram_ready = state.time >= state.enemies[idx].ai.boost_ram_ready_at;
                if ram_ready {
                    state.enemies[idx].ai.boost_ram_ready_at =
                        state.time + BOOST_RAM_COOLDOWN_SECONDS;
                    let ram_damage = (BOOST_RAM_DAMAGE as f32
                        * state.temp_mods.ram_damage_mult
                        * state.current_archetype().ram_damage_mult)
                        .round() as i32;
                    damage_enemy_idx(state, idx, ram_damage, true, "boost ram", &mut events);
                    crate::sim::ships::on_ram(state);
                    if state.player.dash_charges < state.player.dash_max_charges
                        && has_relic(&state.run_permanent_rewards, "relic_feedback_coil")
                    {
                        state.player.dash_cooldown =
                            (state.player.dash_cooldown - 0.4).max(state.time);
                    }
                    state.add_shake(8.0, Some(8.0));
                    let diff = state.enemies[idx].pos - state.player.pos;
                    let cur_d = d2.sqrt();
                    let push_dir = if cur_d > 1e-4 {
                        diff / cur_d
                    } else if input.move_dir.length_squared() > 1e-9 {
                        input.move_dir.normalized()
                    } else {
                        Vec2::new(1.0, 0.0)
                    };
                    if is_boss {
                        state.enemies[idx].pos = clamp_entity_to_map(
                            state.enemies[idx].pos + push_dir * 20.0,
                            state.room_radius,
                            enemy_pad,
                            &state.map_type,
                        );
                        state.player.pos = clamp_entity_to_map(
                            state.player.pos - push_dir * 36.0,
                            state.room_radius,
                            p_pad,
                            &state.map_type,
                        );
                        state.perception_mem.player_knocked_back = true;
                    } else {
                        let push_dist = ((hit_r - cur_d) + 24.0).max(45.0);
                        state.enemies[idx].pos = clamp_entity_to_map(
                            state.enemies[idx].pos + push_dir * push_dist,
                            state.room_radius,
                            enemy_pad,
                            &state.map_type,
                        );
                    }
                    if state.enemies[idx].hp <= 0 {
                        let chains = state.runtime.enable_powerup_edges;
                        kill_enemy_by_id(state, eid, true, chains, &mut events);
                    }
                }
                if is_boss {
                    damage_player(state, ENEMY_CONTACT_DAMAGE, "boss contact", 0.6);
                } else if !stunned {
                    let cdmg = ((ENEMY_CONTACT_DAMAGE as f32) * 0.4).round() as i32;
                    damage_player(state, cdmg, "boost ram contact", 0.25);
                }
            } else if is_boss {
                damage_player(state, ENEMY_CONTACT_DAMAGE, "boss contact", 0.6);
                let cur_d = d2.sqrt();
                let push_dir = if cur_d > 1e-4 {
                    (state.player.pos - epos) / cur_d
                } else {
                    Vec2::new(1.0, 0.0)
                };
                state.player.pos = clamp_entity_to_map(
                    state.player.pos + push_dir * 40.0,
                    state.room_radius,
                    p_pad,
                    &state.map_type,
                );
                state.perception_mem.player_knocked_back = true;
            } else if stunned {
                // Stunned non-boss enemies do not damage on passive contact
            } else if bulwark::carries_shield(state.enemies[idx].role)
                || matches!(
                    state.enemies[idx].role,
                    crate::sim::enemy::EnemyRole::Splitter | crate::sim::enemy::EnemyRole::Burrower
                )
            {
                // It does not burst on touch: it gives ground, and only its bash hurts.
                let away = crate::sim::steer::safe_dir(epos - state.player.pos, Vec2::new(1.0, 0.0));
                state.enemies[idx].pos = clamp_entity_to_map(
                    state.player.pos + away * (hit_r + 1.0),
                    state.room_radius,
                    enemy_pad,
                    &state.map_type,
                );
            } else {
                let damage = match state.enemies[idx].behavior.as_str() {
                    "swarm" => 6,
                    "tank" => 12,
                    "shard" => 6,
                    _ => ENEMY_CONTACT_DAMAGE,
                };
                damage_player(state, damage, "enemy contact", 0.18);
                kill_enemy_uncredited(state, eid, false, false, &mut events);
            }
        }
    }

    // Afterburn tick
    if (state.runtime.enable_afterburn || crate::sim::ships::leaves_fire(state))
        && !state.afterburn.segments.is_empty()
    {
        let ab_enemies: Vec<(u64, Vec2, bool)> = state
            .enemies
            .iter()
            .filter(|e| !e.is_dead && e.hp > 0)
            .map(|e| (e.id, e.pos, e.is_boss()))
            .collect();
        let hits = state.afterburn.collect_hits(state.time, &ab_enemies);
        let hit_ids: Vec<(u64, i32)> = hits
            .into_iter()
            .map(|(i, dmg)| (ab_enemies[i].0, dmg))
            .collect();
        let burn = state.effect_damage(Tag::Blast, 0.08) as f32 / crate::sim::config::AFTERBURN_DAMAGE as f32;
        for (eid, dmg) in hit_ids {
            let dmg = (dmg as f32 * burn.max(1.0)).round() as i32;
            if let Some(idx) = state.enemies.iter().position(|e| e.id == eid) {
                damage_enemy_idx(state, idx, dmg, false, "afterburn", &mut events);
                if state.enemies[idx].hp <= 0 {
                    kill_enemy_by_id(state, eid, true, false, &mut events);
                }
            }
        }
    }

    // Pending reflector bounce releases (ticked on enemy_dt after 0.16s telegraph)
    let mut ri = 0;
    while ri < state.pending_reflects.len() {
        state.pending_reflects[ri].delay_left -= enemy_dt;
        if state.pending_reflects[ri].delay_left <= 0.0 {
            let pr = state.pending_reflects.swap_remove(ri);
            state.projectiles.push(
                Projectile::new(
                    pr.pos,
                    pr.dir * ELITE_REFLECT_SPEED,
                    pr.damage,
                    2.0,
                    "enemy",
                    "bullet",
                )
                .with_source("reflector"),
            );
        } else {
            ri += 1;
        }
    }

    // Projectiles steering, motion, ricochet, obstacle & expiry
    let homing_targets: Vec<(u64, Vec2)> = state
        .enemies
        .iter()
        .filter(|e| !e.is_dead && e.hp > 0 && !e.is_buried())
        .map(|e| (e.id, e.pos))
        .collect();
    let player_homing_active = timed_active(state.player.homing_until, state.time);
    let new_locks = steer_homing_projectiles(
        &mut state.projectiles,
        &homing_targets,
        dt,
        player_homing_active,
    );
    for _ in 0..new_locks {
        events.push(SimEvent::AudioCue("homing_lock"));
    }

    let player_ricochet_active = timed_active(state.player.ricochet_until, state.time);
    let diamond_map = diamond_ricochet_bonus(&state.map_type);
    let player_max_bounces = (if player_ricochet_active {
        crate::sim::config::RICOCHET_BOUNCES
    } else {
        0
    }) + state.mutations.extra_bounces()
        + if diamond_map { 1 } else { 0 }
        + if state.rules.ricochet_chaos { 1 } else { 0 }
        + crate::sim::ships::extra_bounces(state);
    let split_on_bounce = state.mutations.stacks_of("ricochet_split") > 0;
    let mut split_spawns: Vec<Projectile> = Vec::new();
    let mut pi = 0;
    while pi < state.projectiles.len() {
        let is_player_p = state.projectiles[pi].owner == "player";
        let step_dt = if is_player_p { dt } else { enemy_dt };
        state.projectiles[pi].step(step_dt);

        if is_player_p {
            let can_ricochet =
                player_max_bounces > 0 && state.projectiles[pi].projectile_type != "mortar";
            match step_ricochet_bounce_with_limit(
                &mut state.projectiles[pi],
                can_ricochet,
                state.room_radius,
                &state.map_type,
                player_max_bounces,
            ) {
                RicochetStep::Bounced(bpos) => {
                    if diamond_map && !state.projectiles[pi].diamond_boosted {
                        state.projectiles[pi].diamond_boosted = true;
                        state.projectiles[pi].damage = ((state.projectiles[pi].damage as f32)
                            * DIAMOND_BOUNCE_DAMAGE_MULT)
                            .round()
                            .max(1.0) as i32;
                    }
                    if split_on_bounce
                        && !state.projectiles[pi].from_split
                        && state.projectiles[pi].bounces_taken == 1
                        && split_spawns.len() < 18
                    {
                        let base = &state.projectiles[pi];
                        let base_ang = base.vel.y.atan2(base.vel.x);
                        let base_spd = base.vel.length();
                        let mini_dmg = ((base.damage as f32) * 0.55).round().max(1.0) as i32;
                        for sign in [-1.0_f32, 1.0_f32] {
                            let ang = base_ang + sign * 0.32;
                            let mut mini = base.clone();
                            mini.pos = bpos;
                            mini.prev_pos = Some(bpos);
                            mini.vel = Vec2::new(ang.cos(), ang.sin()) * base_spd;
                            mini.damage = mini_dmg;
                            mini.from_split = true;
                            mini.bounces_taken = player_max_bounces;
                            mini.ttl = mini.ttl.min(1.0);
                            split_spawns.push(mini);
                        }
                    }
                    events.push(SimEvent::HitParticles {
                        pos: bpos,
                        color: if diamond_map {
                            [130, 245, 255]
                        } else {
                            powerup_color("ricochet")
                        },
                    });
                    events.push(SimEvent::AudioCue("ricochet"));
                }
                RicochetStep::Spent(_) => {}
                RicochetStep::None => {}
            }
        } else if state.rules.ricochet_chaos
            && !matches!(
                state.projectiles[pi].projectile_type.as_str(),
                "bomb" | "egg_pod" | "slag_boulder" | "mortar" | "boomerang_lance"
            )
        {
            step_ricochet_bounce_with_limit(
                &mut state.projectiles[pi],
                true,
                state.room_radius,
                &state.map_type,
                1,
            );
        }

        if state.runtime.enable_obstacles && !state.obstacles.is_empty() {
            let p = &state.projectiles[pi];
            let pr = SimState::projectile_radius_of(&p.projectile_type);
            let hit_obs = state
                .obstacles
                .iter()
                .enumerate()
                .filter_map(|(idx, ob)| {
                    projectile_circle_impact(p, ob.pos, ob.radius + pr)
                        .map(|(path_order, hit_t, impact)| (path_order, hit_t, idx, impact))
                })
                .min_by(|a, b| {
                    a.0.cmp(&b.0)
                        .then_with(|| a.1.total_cmp(&b.1))
                        .then_with(|| a.2.cmp(&b.2))
                });
            if let Some((_, _, obstacle_idx, impact)) = hit_obs {
                let mut removed = state.projectiles.swap_remove(pi);
                removed.pos = impact;
                let obstacle_damage = if removed.owner == "player" {
                    removed.damage.max(1)
                } else {
                    0
                };
                impact_obstacle_idx(state, obstacle_idx, obstacle_damage, &mut events);
                if removed.owner == "enemy" && removed.projectile_type == "bomb" {
                    explode_enemy_bomb(state, &removed, &mut events);
                } else {
                    resolve_player_projectile_retirement(state, &removed, None, &mut events);
                }
                continue;
            }
        }

        pi += 1;
    }
    if !split_spawns.is_empty() {
        state.projectiles.extend(split_spawns);
    }

    // Critical hit shards step
    if state.runtime.enable_shards && !state.shards.shards.is_empty() {
        let shard_targets: Vec<(u64, Vec2, f32)> = state
            .enemies
            .iter()
            .filter(|e| !e.is_dead && e.hp > 0)
            .map(|e| (e.id, e.pos, e.radius))
            .collect();
        let shard_hits = state.shards.step(dt, &shard_targets);
        for (target_snap_idx, amount, _) in shard_hits {
            let tid = shard_targets[target_snap_idx].0;
            if let Some(ei) = state.enemies.iter().position(|e| e.id == tid) {
                damage_enemy_idx(state, ei, amount, false, "critical shard", &mut events);
                if state
                    .enemies
                    .iter()
                    .position(|e| e.id == tid)
                    .is_some_and(|i| state.enemies[i].hp <= 0)
                {
                    kill_enemy_by_id(state, tid, true, false, &mut events);
                }
            }
        }
    }

    // Projectile vs Enemy / Player swept-segment hits
    let mut i = 0;
    while i < state.projectiles.len() {
        let p_owner = state.projectiles[i].owner.clone();
        let pr = SimState::projectile_radius_of(&state.projectiles[i].projectile_type);

        if p_owner == "player" {
            // Check player projectile against fleeing Loot Drone objective first.
            let hit_drone = match &mut state.objective {
                Some(ArenaObjective::LootDrone(d)) => {
                    projectile_circle_impact(&state.projectiles[i], d.pos, d.radius + pr).map(
                        |(_, _, impact)| {
                            let dmg = state.projectiles[i].damage;
                            d.hp -= dmg;
                            d.hit_flash = 0.12;
                            (impact, d.hp <= 0, d.pos)
                        },
                    )
                }
                _ => None,
            };
            if let Some((impact, killed, dpos)) = hit_drone {
                events.push(SimEvent::HitParticles {
                    pos: impact,
                    color: [255, 224, 108],
                });
                events.push(SimEvent::Audio {
                    clip: "hit",
                    volume: 0.48,
                    pitch_jitter: 0.06,
                    min_gap: 0.04,
                });
                if killed {
                    state.objective = None;
                    complete_loot_drone(state, dpos, &mut events);
                }
                if state.projectiles[i].pierce_left > 0 {
                    state.projectiles[i].pierce_left -= 1;
                } else {
                    state.projectiles.swap_remove(i);
                    continue;
                }
            }

            let mut candidates: Vec<(usize, f32, u64, Vec2)> = state
                .enemies
                .iter()
                .filter(|e| {
                    !e.is_dead && e.hp > 0 && !e.is_buried() && !state.projectiles[i].hit_ids.contains(&e.id)
                })
                .filter_map(|e| {
                    projectile_circle_impact(&state.projectiles[i], e.pos, e.radius + pr)
                        .map(|(path_order, hit_t, impact)| (path_order, hit_t, e.id, impact))
                })
                .collect();
            // Raised shields are contacts of their own, met in path order with the bodies.
            for e in &state.enemies {
                let shot = &state.projectiles[i];
                let key = e.id | bulwark::SHIELD_BIT;
                if shot.hit_ids.contains(&key) {
                    continue;
                }
                if let Some((leg, t, at)) = bulwark::intercept(e, shot, pr) {
                    candidates.push((leg, t, key, at));
                }
            }
            candidates.sort_by(|a, b| {
                a.0.cmp(&b.0)
                    .then_with(|| a.1.total_cmp(&b.1))
                    .then_with(|| a.2.cmp(&b.2))
            });

            let mut candidate_idx = 0;
            let mut projectile_retired = false;
            while candidate_idx < candidates.len() {
                let (_, _, eid, impact) = candidates[candidate_idx];
                candidate_idx += 1;
                if eid & bulwark::SHIELD_BIT != 0 {
                    let Some(si) = state.enemies.iter().position(|e| {
                        e.id == eid & !bulwark::SHIELD_BIT && bulwark::is_up(e)
                    }) else {
                        continue;
                    };
                    let shot = &mut state.projectiles[i];
                    shot.hit_ids.push(eid);
                    let force = shot.damage;
                    if bulwark::pierces(shot) {
                        shot.damage = (shot.damage / 2).max(1);
                        bulwark::damage(state, si, force, impact, &mut events);
                        continue;
                    }
                    bulwark::damage(state, si, force, impact, &mut events);
                    let mut removed = state.projectiles.swap_remove(i);
                    removed.pos = impact;
                    resolve_player_projectile_retirement(state, &removed, None, &mut events);
                    projectile_retired = true;
                    break;
                }
                let Some(ei) = state
                    .enemies
                    .iter()
                    .position(|e| e.id == eid && !e.is_dead && e.hp > 0)
                else {
                    continue;
                };
                state.projectiles[i].hit_ids.push(eid);
                let pdmg = state.projectiles[i].damage;
                let pcrit = state.projectiles[i].is_crit;
                if reflect_back(state, eid, pdmg, &mut events) {
                    let mut removed = state.projectiles.swap_remove(i);
                    removed.pos = impact;
                    resolve_player_projectile_retirement(state, &removed, Some(eid), &mut events);
                    projectile_retired = true;
                    break;
                }

                let epos = state.enemies[ei].pos;
                let beh = state.enemies[ei].behavior.clone();
                let ecolor = enemy_color(&beh, false);

                let source = if state.projectiles[i].weapon_name.is_empty() {
                    "player projectile"
                } else if state.projectiles[i].projectile_type == "missile" {
                    "heavy cannon direct hit"
                } else if state.projectiles[i].projectile_type == "mortar" {
                    "siege mortar direct hit"
                } else if state.projectiles[i].projectile_type == "flak" {
                    "flak shell direct hit"
                } else {
                    "player weapon projectile"
                };
                damage_enemy_idx(state, ei, pdmg, pcrit, source, &mut events);
                hit_shake += if pcrit {
                    SHAKE_CRIT_IMPULSE
                } else {
                    SHAKE_HIT_IMPULSE * ((pdmg as f32) / 10.0).clamp(0.5, 1.5)
                };
                events.push(SimEvent::HitParticles {
                    pos: epos,
                    color: ecolor,
                });

                if state.projectiles[i].pierce_left > 0 {
                    crate::sim::ships::on_pierce(state, eid, epos);
                }
                if state.mutations.stacks_of("cryo_rounds") > 0 {
                    state.enemies[ei].chill_until = state.time + CHILL_SECONDS;
                }
                if pcrit {
                    crate::sim::evolution::queue_strike(state, epos);
                }
                crate::sim::families::on_gun_hit(state, epos);
                if state.mutations.stacks_of("chain_arc") > 0 {
                    // An arc can kill a boss, which clears that boss's shots and shifts this list.
                    state.projectiles[i].owner = ACTIVE_PLAYER_SHOT.to_string();
                    chain_from_chance(state, epos, pcrit, &mut events);
                    let Some(new_i) = reclaim_active_shot(state) else {
                        projectile_retired = true;
                        break;
                    };
                    i = new_i;
                }
                if state.runtime.enable_shards && can_split_crit(&state.projectiles[i]) {
                    let shard_col = state
                        .run_skin
                        .shot_palette()
                        .map(|p| p.bullet)
                        .unwrap_or_else(|| get_weapon_color(&state.projectiles[i].projectile_type));
                    state.shards.spawn_crit_shards(
                        impact,
                        state.projectiles[i].vel,
                        pdmg,
                        eid,
                        shard_col,
                    );
                }

                // Looked up by id: the arc may have removed enemies ahead of this one.
                if state.enemies.iter().any(|e| e.id == eid && e.hp <= 0) {
                    state.projectiles[i].owner = ACTIVE_PLAYER_SHOT.to_string();
                    if state.runtime.enable_powerup_edges {
                        kill_enemy_by_id(state, eid, true, true, &mut events);
                    } else {
                        kill_enemy_by_id(state, eid, true, false, &mut events);
                        chain_from(state, epos, &mut events);
                    }
                    let Some(new_i) = reclaim_active_shot(state) else {
                        projectile_retired = true;
                        break;
                    };
                    i = new_i;
                }

                if state.projectiles[i].pierce_left > 0 {
                    state.projectiles[i].pierce_left -= 1;
                    state.projectiles[i].pierced_count =
                        state.projectiles[i].pierced_count.saturating_add(1);
                    if state.mutations.stacks_of("piercing_core") > 0
                        && state.projectiles[i].pierced_count <= 4
                    {
                        state.projectiles[i].damage = ((state.projectiles[i].damage as f32) * 1.20)
                            .round()
                            .max(1.0) as i32;
                    }
                    continue;
                }

                let mut removed = state.projectiles.swap_remove(i);
                removed.pos = impact;
                resolve_player_projectile_retirement(state, &removed, Some(eid), &mut events);
                projectile_retired = true;
                break;
            }
            if !projectile_retired {
                let retire_at = state.projectiles[i].boundary_spent.or_else(|| {
                    state.projectiles[i]
                        .ttl_expired
                        .then_some(state.projectiles[i].pos)
                });
                if let Some(impact) = retire_at {
                    let mut removed = state.projectiles.swap_remove(i);
                    removed.pos = impact;
                    resolve_player_projectile_retirement(state, &removed, None, &mut events);
                    continue;
                }
                i += 1;
            }
            continue;
        } else {
            let ppos = state.player.pos;
            let hit_r = pr + player_radius;
            if state.projectiles[i].projectile_type == "boomerang_lance" {
                let stage = state.projectiles[i].boomerang_stage;
                state.projectiles[i].boomerang_timer -= enemy_dt;
                if stage == 0 && state.projectiles[i].boomerang_timer <= 0.0 {
                    state.projectiles[i].boomerang_stage = 1;
                    state.projectiles[i].boomerang_timer = 0.45;
                    state.projectiles[i].vel = Vec2::ZERO;
                } else if stage == 1 && state.projectiles[i].boomerang_timer <= 0.0 {
                    state.projectiles[i].boomerang_stage = 2;
                    let owner_pos = state
                        .enemies
                        .iter()
                        .find(|e| e.id == state.projectiles[i].boomerang_owner_id)
                        .map(|e| e.pos)
                        .unwrap_or(Vec2::ZERO);
                    let ret_dir = (owner_pos - state.projectiles[i].pos).normalized();
                    let ret_dir = if ret_dir.length_squared() > 1e-6 {
                        ret_dir
                    } else {
                        Vec2::new(1.0, 0.0)
                    };
                    let spd = state.projectiles[i].boomerang_speed.max(240.0) * 1.18;
                    state.projectiles[i].vel = ret_dir * spd;
                }
            }
            if !matches!(
                state.projectiles[i].projectile_type.as_str(),
                "bomb" | "egg_pod" | "slag_boulder"
            ) {
                if let Some((_, _, impact)) =
                    projectile_circle_impact(&state.projectiles[i], ppos, hit_r)
                {
                    let mut removed = state.projectiles.swap_remove(i);
                    removed.pos = impact;
                    damage_player(
                        state,
                        removed.damage,
                        "enemy projectile",
                        PLAYER_HIT_GRACE_SECONDS,
                    );
                    continue;
                }
            }
            if state.projectiles[i].ttl_expired {
                let removed = state.projectiles.swap_remove(i);
                match removed.projectile_type.as_str() {
                    "bomb" => explode_enemy_bomb(state, &removed, &mut events),
                    "slag_boulder" => explode_slag_boulder(state, &removed, &mut events),
                    "egg_pod" => {
                        let boss_alive = state
                            .enemies
                            .iter()
                            .any(|e| !e.is_dead && e.hp > 0 && e.is_boss());
                        let cap = state
                            .max_enemies
                            .saturating_add(if boss_alive { 4 } else { 0 });
                        let live_non_boss = state
                            .enemies
                            .iter()
                            .filter(|e| !e.is_dead && e.hp > 0 && !e.is_boss())
                            .count();
                        if live_non_boss < cap {
                            let id = state.alloc_id();
                            let pos = clamp_entity_to_map(
                                removed.pos,
                                state.room_radius,
                                crate::sim::config::enemy_radius("egg_sac") + 6.0,
                                &state.map_type,
                            );
                            let mut sac = crate::sim::level::make_summoned_enemy(
                                id,
                                pos,
                                "egg_sac",
                                state.wave,
                                &state.difficulty,
                                &mut state.rng,
                            );
                            sac.ai.hatch_timer = 3.5;
                            sac.ai.max_hatch_timer = 3.5;
                            let deep = victory::current_mult(state);
                            victory::harden(&mut sac, deep);
                            assign_run_keys(&mut sac, &mut state.enemy_spawn_count);
                            state.enemies.push(sac);
                            events.push(SimEvent::Shockwave {
                                pos,
                                color: [230, 140, 255],
                                max_radius: 42.0,
                                ttl: 0.22,
                            });
                        }
                    }
                    _ => {}
                }
                continue;
            }
        }
        i += 1;
    }

    // Player shots damage destructible Prisma Refraction Nodes
    if !state.refraction_nodes.is_empty() {
        let mut pi_n = 0;
        while pi_n < state.projectiles.len() {
            if state.projectiles[pi_n].owner != "player" {
                pi_n += 1;
                continue;
            }
            let pr = SimState::projectile_radius_of(&state.projectiles[pi_n].projectile_type);
            let mut hit_node = None;
            for (ni, node) in state.refraction_nodes.iter().enumerate() {
                if projectile_circle_impact(&state.projectiles[pi_n], node.pos, node.radius + pr)
                    .is_some()
                {
                    hit_node = Some(ni);
                    break;
                }
            }
            if let Some(ni) = hit_node {
                let dmg = state.projectiles[pi_n].damage;
                state.refraction_nodes[ni].hp -= dmg;
                events.push(SimEvent::HitParticles {
                    pos: state.refraction_nodes[ni].pos,
                    color: [160, 235, 255],
                });
                if state.projectiles[pi_n].pierce_left > 0 {
                    state.projectiles[pi_n].pierce_left -= 1;
                    pi_n += 1;
                } else {
                    state.projectiles.swap_remove(pi_n);
                }
            } else {
                pi_n += 1;
            }
        }
    }

    // Tier-3 Ultra Glintstone Waves (player clock)
    let mut wi = 0;
    while wi < state.ultra_waves.len() {
        let prev_pos = state.ultra_waves[wi].pos;
        let dir = state.ultra_waves[wi].dir;
        let step_dist = state.ultra_waves[wi].speed * dt;
        state.ultra_waves[wi].pos += dir * step_dist;
        state.ultra_waves[wi].ttl -= dt;
        let cur_pos = state.ultra_waves[wi].pos;
        let hw = state.ultra_waves[wi].half_width;
        let perp_dir = Vec2::new(-dir.y, dir.x);
        let seg_a = cur_pos - perp_dir * hw;
        let seg_b = cur_pos + perp_dir * hw;
        let sweep_r = step_dist.max(24.0) * 0.5 + 16.0;

        // Cleave enemy projectiles & traps in the crescent sweep
        state.projectiles.retain(|p| {
            p.owner == "player"
                || point_segment_distance_sq(p.pos, seg_a, seg_b) > (sweep_r + 12.0).powi(2)
        });
        state.traps.retain(|tr| {
            point_segment_distance_sq(tr.pos, seg_a, seg_b) > (sweep_r + tr.radius).powi(2)
        });
        // Shatter boss refraction crystals and Abyssal Containment Cages on contact
        state.refraction_nodes.retain(|n| {
            point_segment_distance_sq(n.pos, seg_a, seg_b) > (sweep_r + n.radius).powi(2)
        });
        let shattered_cages: Vec<u64> = state
            .arena_cages
            .iter()
            .filter(|c| (cur_pos - c.center).length() <= c.current_radius + hw)
            .map(|c| c.owner_id)
            .collect();
        if !shattered_cages.is_empty() {
            state
                .arena_cages
                .retain(|c| !shattered_cages.contains(&c.owner_id));
            for oid in shattered_cages {
                if let Some(boss) = state.enemies.iter_mut().find(|e| e.id == oid) {
                    boss.ai.boss_phase_recovery_left = boss.ai.boss_phase_recovery_left.max(1.2);
                    events.push(SimEvent::Popup {
                        pos: boss.pos + Vec2::new(0.0, 22.0),
                        text: "CAGE SHATTERED!".to_string(),
                        color: [145, 235, 255],
                        big: true,
                    });
                }
            }
        }

        let base_w_dmg = state.ultra_waves[wi].damage;
        let boss_frac = state.ultra_waves[wi].boss_damage_frac;
        let hit_candidates: Vec<u64> = state
            .enemies
            .iter()
            .filter(|e| !e.is_dead && e.hp > 0 && !state.ultra_waves[wi].hit_ids.contains(&e.id))
            .filter(|e| {
                let er = SimState::enemy_radius_of(&e.behavior);
                point_segment_distance_sq(e.pos, seg_a, seg_b) <= (sweep_r + er).powi(2)
                    || point_segment_distance_sq(e.pos, prev_pos, cur_pos) <= (hw + er).powi(2)
            })
            .map(|e| e.id)
            .collect();
        for eid in hit_candidates {
            state.ultra_waves[wi].hit_ids.push(eid);
            if let Some(idx) = state.enemies.iter().position(|e| e.id == eid) {
                let epos = state.enemies[idx].pos;
                let beh = state.enemies[idx].behavior.clone();
                let base_scaled =
                    ((base_w_dmg as f32) * state.mutations.ultra_damage_mult()).round() as i32;
                let dmg = ultra_damage_for_enemy(base_scaled, boss_frac, &state.enemies[idx]);
                damage_enemy_idx(state, idx, dmg, false, "ultra", &mut events);
                events.push(SimEvent::HitParticles {
                    pos: epos,
                    color: enemy_color(&beh, false),
                });
                if state
                    .enemies
                    .iter()
                    .position(|e| e.id == eid)
                    .is_some_and(|i| state.enemies[i].hp <= 0)
                {
                    let chains = state.runtime.enable_powerup_edges;
                    kill_enemy_by_id(state, eid, true, chains, &mut events);
                    state.run_stats.on_ultra_kill();
                }
            }
        }

        if state.ultra_waves[wi].ttl <= 0.0 || cur_pos.length() > state.room_radius * 1.45 + hw {
            state.ultra_waves.swap_remove(wi);
        } else {
            wi += 1;
        }
    }

    // Ground shockwaves: only the moving front hurts, and only once.
    let mut ri = 0;
    while ri < state.shock_rings.len() {
        let ring = &mut state.shock_rings[ri];
        if ring.delay > 0.0 {
            ring.delay -= enemy_dt;
            ri += 1;
            continue;
        }
        let impact = ring.radius <= crate::sim::hazards::SHOCK_RING_START;
        ring.radius += ring.speed * enemy_dt;
        if impact {
            // The blow that raised the ring: weight scales with its reach.
            let heavy = ring.max_radius >= 280.0;
            events.push(SimEvent::Audio {
                clip: if heavy { "explode" } else { "meteor_impact" },
                volume: if heavy { 0.9 } else { 0.5 },
                pitch_jitter: 0.05,
                min_gap: 0.08,
            });
            state.add_shake(if heavy { 11.0 } else { 4.0 }, None);
        }
        let ring = &mut state.shock_rings[ri];
        if ring.radius >= ring.max_radius {
            state.shock_rings.swap_remove(ri);
            continue;
        }
        if !ring.hit_done && ring.front_touches(state.player.pos, player_radius) {
            // Rolling through the front spends it, so it cannot catch the end of the dash.
            ring.hit_done = true;
            if !state.player.is_dashing && ring.damage > 0 {
                let damage = ring.front_damage();
                damage_player(state, damage, "ground shockwave", PLAYER_HIT_GRACE_SECONDS);
            }
        }
        ri += 1;
    }

    // Tick ArenaCages (Ocular Abyss movement-only boundary, enemy_dt)
    let mut ci = 0;
    while ci < state.arena_cages.len() {
        let c = &mut state.arena_cages[ci];
        if c.warn_left > 0.0 {
            c.warn_left = (c.warn_left - enemy_dt).max(0.0);
            let frac = 1.0 - (c.warn_left / c.warn_total.max(0.01)).clamp(0.0, 1.0);
            c.current_radius = c.start_radius + (c.target_radius - c.start_radius) * frac;
        } else {
            c.current_radius = c.target_radius;
            c.ttl -= enemy_dt;
        }
        if c.ttl <= 0.0 {
            state.arena_cages.swap_remove(ci);
        } else {
            ci += 1;
        }
    }

    // Tick BossMeteors (Ocular Abyss Void Meteor Rain, enemy_dt)
    let mut mi = 0;
    while mi < state.boss_meteors.len() {
        state.boss_meteors[mi].warn_left -= enemy_dt;
        if state.boss_meteors[mi].warn_left <= 0.0 {
            let m = state.boss_meteors.swap_remove(mi);
            events.push(SimEvent::AudioCue("meteor_impact"));
            events.push(SimEvent::Shockwave {
                pos: m.pos,
                color: m.color,
                max_radius: m.radius * 1.15,
                ttl: 0.30,
            });
            let hit_r = m.radius + player_radius;
            if dist_sq(m.pos, state.player.pos) <= hit_r * hit_r {
                damage_player(state, m.damage, "void meteor", PLAYER_HIT_GRACE_SECONDS);
            }
        } else {
            mi += 1;
        }
    }

    // Tick PhalanxSpears (Origin Nexus Elden Ring spear arc, enemy_dt)
    let mut si = 0;
    while si < state.phalanx_spears.len() {
        let owner_pos = state
            .enemies
            .iter()
            .find(|e| e.id == state.phalanx_spears[si].owner_id)
            .map(|e| e.pos);
        if !state.phalanx_spears[si].launched {
            if let Some(op) = owner_pos {
                state.phalanx_spears[si].pos = op + state.phalanx_spears[si].orbit_offset;
            }
            if state.phalanx_spears[si].stage_delay > 0.0 {
                state.phalanx_spears[si].stage_delay =
                    (state.phalanx_spears[si].stage_delay - enemy_dt).max(0.0);
                let aim = (state.player.pos - state.phalanx_spears[si].pos).normalized();
                if aim.length_squared() > 1e-6 {
                    state.phalanx_spears[si].dir = aim;
                }
            } else {
                if state.phalanx_spears[si].lock_left >= state.phalanx_spears[si].lock_total - 1e-5
                {
                    let lead = state.player.pos + perception.smoothed_vel * 0.14;
                    let aim = (lead - state.phalanx_spears[si].pos).normalized();
                    if aim.length_squared() > 1e-6 {
                        state.phalanx_spears[si].dir = aim;
                    }
                }
                state.phalanx_spears[si].lock_left -= enemy_dt;
                if state.phalanx_spears[si].lock_left <= 0.0 {
                    state.phalanx_spears[si].launched = true;
                    events.push(SimEvent::Audio {
                        clip: "enemy_shot",
                        volume: 0.58,
                        pitch_jitter: 0.08,
                        min_gap: 0.03,
                    });
                }
            }
            si += 1;
            continue;
        }

        let prev = state.phalanx_spears[si].pos;
        let vel = state.phalanx_spears[si].dir * state.phalanx_spears[si].speed;
        state.phalanx_spears[si].pos += vel * enemy_dt;
        state.phalanx_spears[si].ttl -= enemy_dt;
        let cur = state.phalanx_spears[si].pos;
        let hit_r = 9.0 + player_radius;
        if point_segment_distance_sq(state.player.pos, prev, cur) <= hit_r * hit_r {
            let dmg = state.phalanx_spears[si].damage;
            state.phalanx_spears.swap_remove(si);
            damage_player(state, dmg, "phalanx spear", PLAYER_HIT_GRACE_SECONDS);
            continue;
        }
        let embedded = state.phalanx_spears[si].embed_as_stake
            && (cur - state.phalanx_spears[si].stake_target).length_squared() <= 26.0_f32.powi(2);
        if embedded || state.phalanx_spears[si].ttl <= 0.0 || cur.length() > state.room_radius * 1.3
        {
            let sp = state.phalanx_spears.swap_remove(si);
            if sp.embed_as_stake {
                let stake_pos =
                    clamp_entity_to_map(sp.pos, state.room_radius, 24.0, &state.map_type);
                append_trap_capped(
                    &mut state.traps,
                    Trap::new(stake_pos, 64.0, sp.damage, 1.2, 0.65, "nexus_stake")
                        .with_source(&sp.source),
                );
            }
        } else {
            si += 1;
        }
    }

    // Tick RefractionNodes (Prisma Overlord split-beam crystals, enemy_dt)
    let mut ni = 0;
    while ni < state.refraction_nodes.len() {
        if state.refraction_nodes[ni].hp <= 0 {
            let n = state.refraction_nodes.swap_remove(ni);
            events.push(SimEvent::Shockwave {
                pos: n.pos,
                color: [160, 235, 255],
                max_radius: 48.0,
                ttl: 0.24,
            });
            events.push(SimEvent::AudioCue("kill"));
            continue;
        }
        let delta = state.refraction_nodes[ni].target_pos - state.refraction_nodes[ni].pos;
        let d = delta.length();
        if d > 4.0 {
            let step_d = (260.0 * enemy_dt).min(d);
            state.refraction_nodes[ni].pos += (delta / d) * step_d;
        }
        state.refraction_nodes[ni].fire_cd -= enemy_dt;
        if !state.refraction_nodes[ni].fired_beams && state.refraction_nodes[ni].fire_cd <= 0.0 {
            state.refraction_nodes[ni].fired_beams = true;
            let npos = state.refraction_nodes[ni].pos;
            let src = state.refraction_nodes[ni].source.clone();
            let angles = state.refraction_nodes[ni].active_angles_deg;
            let dmg = (10 + state.wave / 3).min(22);
            let span = state.room_radius * 1.9;
            for deg in angles {
                let rad = deg.to_radians();
                let bdir = Vec2::new(rad.cos(), rad.sin());
                state.lasers.push(
                    LaserBeam::new(
                        npos,
                        npos + bdir * span,
                        dmg,
                        9.0,
                        0.18,
                        0.75,
                        [180, 145, 255],
                        "enemy",
                    )
                    .with_source(&src),
                );
            }
        }
        state.refraction_nodes[ni].ttl -= enemy_dt;
        if state.refraction_nodes[ni].ttl <= 0.0 {
            state.refraction_nodes.swap_remove(ni);
        } else {
            ni += 1;
        }
    }

    // Tick GravityFields (Eclipse Archon Totality pull + safe-corona pulse, enemy_dt)
    let mut gi = 0;
    while gi < state.gravity_fields.len() {
        let owner_pos = state
            .enemies
            .iter()
            .find(|e| e.id == state.gravity_fields[gi].owner_id)
            .map(|e| e.pos);
        if let Some(op) = owner_pos {
            state.gravity_fields[gi].center = op;
        }
        let gf = &mut state.gravity_fields[gi];
        gf.safe_angle_rad = (gf.safe_angle_rad + gf.angular_vel_rad_s * enemy_dt).rem_euclid(TAU);
        if gf.warn_left > 0.0 {
            gf.warn_left = (gf.warn_left - enemy_dt).max(0.0);
        } else {
            gf.ttl -= enemy_dt;
            gf.pulse_cd -= enemy_dt;
            if gf.pulse_cd <= 0.0 {
                gf.pulse_cd = 0.72;
                let offset = state.player.pos - gf.center;
                if offset.length() > 54.0 {
                    let p_ang = offset.y.atan2(offset.x);
                    let delta = (p_ang - gf.safe_angle_rad + PI).rem_euclid(TAU) - PI;
                    if delta.abs() > gf.safe_half_arc_rad {
                        let dmg = gf.outer_damage;
                        damage_player(state, dmg, "eclipse totality", PLAYER_HIT_GRACE_SECONDS);
                    }
                }
            }
        }
        if state.gravity_fields[gi].ttl <= 0.0 {
            state.gravity_fields.swap_remove(gi);
        } else {
            gi += 1;
        }
    }

    // Tick PendingSplits (delayed elite splitter mitosis so splitlings don't frame-0 contact-hit)
    let mut spli = 0;
    while spli < state.pending_splits.len() {
        state.pending_splits[spli].delay_left -= enemy_dt;
        if state.pending_splits[spli].delay_left <= 0.0 {
            let ps = state.pending_splits.swap_remove(spli);
            let child_pad = SimState::enemy_radius_of(&ps.behavior) + 6.0;
            for offset in ps.offsets {
                let pos = clamp_entity_to_map(
                    ps.pos + offset,
                    state.room_radius,
                    child_pad,
                    &state.map_type,
                );
                let cid = state.alloc_id();
                let mut child = Enemy::new(cid, pos, ps.hp, ps.speed, &ps.behavior);
                child.max_hp = ps.hp;
                child.attack_cd = 0.6;
                child.ai.attack_mult = ps.attack_mult;
                assign_run_keys(&mut child, &mut state.enemy_spawn_count);
                state.enemies.push(child);
            }
            events.push(SimEvent::AudioCue("split"));
            events.push(SimEvent::Shockwave {
                pos: ps.pos,
                color: [165, 235, 130],
                max_radius: 40.0,
                ttl: 0.22,
            });
        } else {
            spli += 1;
        }
    }

    // LaserBeams tick
    let mut li = 0;
    while li < state.lasers.len() {
        let ldt = if state.lasers[li].owner == "enemy" || state.lasers[li].owner == "telegraph" {
            enemy_dt
        } else {
            dt
        };
        state.lasers[li].t += ldt;
        if state.lasers[li].owner == "enemy"
            && state.lasers[li].t >= state.lasers[li].warn
            && !state.lasers[li].hit_done
        {
            let hit_r = state.lasers[li].thickness * 0.55 + player_radius * 0.35;
            if point_segment_distance_sq(
                state.player.pos,
                state.lasers[li].start,
                state.lasers[li].end,
            ) <= hit_r * hit_r
            {
                state.lasers[li].hit_done = true;
                let dmg = state.lasers[li].damage;
                let s = state.lasers[li].start;
                let e = state.lasers[li].end;
                let c = state.lasers[li].color;
                damage_player(state, dmg, "enemy laser", PLAYER_HIT_GRACE_SECONDS);
                events.push(SimEvent::LaserBeamFx {
                    start: s,
                    end: e,
                    color: c,
                });
            }
        }
        if state.lasers[li].t >= state.lasers[li].warn + state.lasers[li].ttl {
            state.lasers.swap_remove(li);
        } else {
            li += 1;
        }
    }

    // Arbitrate contact, projectiles and beams together before collecting healing pickups.
    resolve_pending_player_damage(state, &mut events);

    // Powerups magnet pull & collection
    let (mag_r_mult, mag_pull_mult) = pickup_magnet_mods(&state.player, state.time);
    let relic_magnet_bonus = if has_relic(&state.run_permanent_rewards, "relic_graviton") {
        72.0
    } else {
        0.0
    };
    let mag_bonus = state.temp_mods.magnet
        + relic_magnet_bonus
        + state.mutations.magnet_bonus()
        + state.items.stats.value(Stat::PickupReach);
    let mut pui = 0;
    while state.player.hp > 0 && pui < state.powerups.len() {
        let is_special = matches!(state.powerups[pui].kind.as_str(), "weapon" | "ultra");
        let base_mag = if is_special {
            MAGNET_RADIUS_SPECIAL
        } else {
            MAGNET_RADIUS_NORMAL
        };
        let mag_r =
            (base_mag + mag_bonus) * mag_r_mult * crate::sim::ships::magnet_reach(state);
        let mut d2 = dist_sq(state.powerups[pui].pos, state.player.pos);
        if d2 > 1e-12 && d2 < mag_r * mag_r {
            let d = d2.sqrt();
            let pull = (state.player.pos - state.powerups[pui].pos) / d;
            let pull_spd =
                (PICKUP_PULL_BASE_SPEED + (mag_r - d) * PICKUP_PULL_NEARBY_GAIN) * mag_pull_mult;
            state.powerups[pui].pos += pull * (pull_spd * dt);
            d2 = dist_sq(state.powerups[pui].pos, state.player.pos);
        }

        let pick_r = if is_special {
            PICKUP_RADIUS_SPECIAL
        } else {
            PICKUP_RADIUS_NORMAL
        };
        if d2 < pick_r * pick_r {
            let pu = state.powerups.swap_remove(pui);
            let col = powerup_color(&pu.kind);
            events.push(SimEvent::PickupCollection {
                pos: pu.pos,
                color: col,
            });
            let rare = is_rare_powerup(&pu.kind);
            let previous_fire_rate = state.effective_player_fire_rate();
            state.player.powerup_time_mult = scavenger_time_mult(&state.mutations)
                * state.items.stats.value(Stat::PowerupTime);
            let outcome = apply_powerup(
                &mut state.player,
                &pu,
                state.time,
                state.wave,
                &mut state.chain,
                &mut state.repulsor,
                &mut state.rng,
            );
            if pu.kind == "weapon" {
                if state.temp_mods.weapon_time_mult > 1.0 {
                    let duration = state.player.weapon_until - state.time;
                    state.player.weapon_until =
                        state.time + duration * state.temp_mods.weapon_time_mult;
                }
                if has_relic(&state.run_permanent_rewards, "relic_salvage_mesh") {
                    restore_reward_shield(state, 10, &mut events);
                }
            }
            shorten_pending_fire_cooldown(state, previous_fire_rate);
            crate::sim::ships::on_pickup(state);
            crate::sim::families::on_pickup(state, &mut events);
            state.run_stats.on_pickup();
            events.push(SimEvent::Audio {
                clip: match outcome.sound {
                    PickupSound::Rare => "pickup_rare",
                    PickupSound::Normal => "pickup",
                },
                volume: if rare { 0.85 } else { 0.7 },
                pitch_jitter: 0.04,
                min_gap: 0.0,
            });
            if outcome.repulsor_fired {
                trigger_repulsor_shockwave(state, &mut events);
            }
            if outcome.nova_fired {
                crate::sim::evolution::nova_bomb(state, &mut events);
            }
            if outcome.xp_level_frac > 0.0 {
                let xp = (state.xp_next as f32 * outcome.xp_level_frac).round() as i32;
                grant_xp(state, xp, &mut events);
            }
            if pu.kind == "drone" {
                events.push(SimEvent::AudioCue("drone_spawn"));
            }
            if let Some(cue) = outcome.extra_cue {
                events.push(SimEvent::AudioCue(cue));
            }
            if rare {
                events.push(SimEvent::PickupRing {
                    pos: pu.pos,
                    color: col,
                });
            }
            if let Some(text) = outcome.popup_text {
                events.push(SimEvent::Popup {
                    pos: pu.pos,
                    text,
                    color: col,
                    big: rare,
                });
            }
            continue;
        }
        pui += 1;
    }

    // Remove non-killed dead enemies (hatched egg sacs)
    let mut ei = 0;
    while ei < state.enemies.len() {
        if state.enemies[ei].hp <= 0 && !state.enemies[ei].is_dead {
            let e = state.enemies.swap_remove(ei);
            remove_telegraph(&mut state.lasers, e.ai.telegraph_beam_id);
            events.push(SimEvent::DeathExplosion {
                pos: e.pos,
                color: enemy_color(&e.behavior, false),
                behavior: e.behavior,
            });
        } else {
            ei += 1;
        }
    }

    crate::sim::squads::rouse_stragglers(state, enemy_dt);
    tick_elite_menders(state, enemy_dt, dt, &mut events);
    tick_engineer_support(state, enemy_dt, dt, &mut events);
    tick_active_elites(state, enemy_dt, &mut events);

    // Resolve the final hit before granting score, healing, upgrades or boss rewards.
    if state.player.hp > 0
        && state.wave_active
        && state.enemies.is_empty()
        && state.pending_splits.is_empty()
        // A telegraphed return shot is committed even if its owner dies.
        // Finish its flight before announcing a safe salvage window.
        && state.pending_reflects.is_empty()
        && !state
            .projectiles
            .iter()
            .any(|p| p.owner == "enemy" && p.source == "reflector")
    {
        state.run_stats.on_wave_clear();
        state.run_stats.on_arena_clear(&state.map_type);
        let cleared_wave = state.wave;
        state.wave_active = false;
        // The intermission is safe for collecting salvage, including after the reward screen.
        state.projectiles.retain(|p| p.owner == "player");
        state.lasers.retain(|l| l.owner == "player");
        state.thunders.clear();
        state.traps.clear();
        state.arena_cages.clear();
        state.boss_meteors.clear();
        state.shock_rings.clear();
        state.phalanx_spears.clear();
        state.refraction_nodes.clear();
        state.gravity_fields.clear();
        if let Some(mut ev) = state.arena_event.take() {
            end_wave_event(&mut ev, &mut []);
        }
        state.objective = None;
        state.last_wave_clear = state.time;
        state.wave += 1;
        let relic_repair = if has_relic(&state.run_permanent_rewards, "relic_soul_rivet") {
            6
        } else {
            0
        };
        let repair = relic_repair + state.temp_mods.hull_on_clear;
        advance_temp_rewards(&mut state.active_temp_rewards);
        state.temp_mods = recompute_temp_mods(&state.active_temp_rewards);
        if repair > 0 {
            let recovered = (state.player.max_hp - state.player.hp).clamp(0, repair);
            state.player.hp += recovered;
            if recovered > 0 {
                events.push(SimEvent::Popup {
                    pos: state.player.pos,
                    text: format!("+{recovered} HULL"),
                    color: [128, 255, 188],
                    big: false,
                });
                events.push(SimEvent::HitParticles {
                    pos: state.player.pos,
                    color: [128, 255, 188],
                });
            }
        }

        if state.fanfare_stamp != Some(state.time) {
            events.push(SimEvent::Audio {
                clip: "wave_clear",
                volume: 0.8,
                pitch_jitter: 0.0,
                min_gap: FANFARE_MIN_GAP,
            });
        }
        let boss_every = state.rules.boss_wave_every.max(1);
        if cleared_wave % boss_every != 0 {
            events.push(SimEvent::Banner {
                title: format!("WAVE {cleared_wave:02} CLEARED"),
                subtitle: "Next wave incoming".to_string(),
                color: [120, 240, 170],
                duration: 2.0,
            });
        }
        let new_segment = (state.wave - 1) / 5;
        if new_segment != state.layout_segment {
            state.layout_segment = new_segment;
        }
        maybe_spawn_wave_powerup(
            state.wave,
            &state.difficulty,
            state.room_radius,
            &state.map_type,
            &state.rules,
            &mut state.pity,
            &mut state.rng,
            &mut state.powerups,
        );

        state.score.on_wave_clear(cleared_wave);
        crate::sim::sectors::on_wave_clear(state, cleared_wave % boss_every == 0);
        crate::sim::items::on_wave_clear(state, cleared_wave, &mut events);
        crate::sim::intermission::queue_after_wave(
            state,
            cleared_wave,
            cleared_wave % boss_every == 0,
        );
        events.push(SimEvent::WaveCleared(cleared_wave));

        if !victory::check_win(state, cleared_wave, &mut events) && cleared_wave % boss_every == 0 {
            open_boss_reward(state, &mut events);
        }
    }
    // The sim stops here until the player answers, so no impact is left shaking the view.
    if state.victory_pending {
        state.hitstop = 0.0;
        state.shake = 0.0;
        hit_shake = 0.0;
    }

    if hit_shake > 0.0 {
        state.add_shake(hit_shake.min(SHAKE_HIT_FRAME_MAX), Some(SHAKE_HIT_CEILING));
    }
    if state.shake > 0.0 {
        state.shake = (state.shake - dt * SHAKE_DECAY).max(0.0);
    }

    state
        .score
        .update_with_grace(dt, state.temp_mods.combo_grace);
    state.chain.prune(state.time);

    if state.player.hp <= 0 {
        // The run ends here: a boss reward offered on the same step is withdrawn so the
        // player is not asked to pick a reward while dead.
        state.pending_boss_reward = None;
        state.pending_mutation_offer = None;
        state.victory_pending = false;
        // Record the final run numbers inside the sim so the replay hash (which includes
        // RunStats) matches what replay_and_verify reproduces. `finish` is idempotent.
        let best_combo = state.score.best_combo;
        let (score, wave, survived_s) = (state.score.score, state.wave, state.time);
        state
            .run_stats
            .finish(score, wave, survived_s, Some(best_combo));
        state.game_over = true;
        events.push(SimEvent::GameOver);
    } else {
        crate::sim::ships::tick(state, dt, &mut events);
        crate::sim::sectors::on_step(state, hull_before, &mut events);
        maybe_open_pending_mutation_draft(state, &mut events);
        crate::sim::sectors::bless_draft(state);
        crate::sim::intermission::advance(state, &mut events);
    }

    events
}
