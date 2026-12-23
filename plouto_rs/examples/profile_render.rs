use std::time::Instant;

use plouto_rs::render::sdf::SdfBatch;
use plouto_rs::render::text::TextBatch;
use plouto_rs::render::world::WorldRenderer;
use plouto_rs::sim::enemy::{Enemy, EnemySubState};
use plouto_rs::sim::hazards::{ArenaCage, BossMeteor, GravityField, PhalanxSpear, RefractionNode, Trap};
use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::projectile::Projectile;
use plouto_rs::sim::state::{RunSetup, SimState};

const WARMUP_FRAMES: usize = 30;
const MEASURED_FRAMES: usize = 240;
const VIEW_W: f32 = 1280.0;
const VIEW_H: f32 = 720.0;
const GOLDEN_ANGLE: f32 = 2.399_963_1;

const ENEMY_ROLES: [&str; 11] = [
    "chaser", "bomber", "ranged", "sniper", "tank", "charger", "spitter", "flyer", "engineer",
    "swarm", "egg_sac",
];
const ELITE_AFFIXES: [&str; 5] = ["swift", "warden", "mender", "shielded", "splitter"];

fn build_scene(spread_radius: f32, boss_kind: &str) -> (SimState, WorldRenderer) {
    let mut state = SimState::new(RunSetup {
        difficulty: "hard".to_string(),
        seed: 4242,
        map_type: "circle".to_string(),
        view_w: VIEW_W as u32,
        view_h: VIEW_H as u32,
        ..RunSetup::default()
    });
    state.wave = 15;
    state.time = 12.5;
    state.enemies.clear();

    for i in 0..64 {
        let role = ENEMY_ROLES[i % ENEMY_ROLES.len()];
        let frac = ((i + 1) as f32) / 64.0;
        let radius = spread_radius * frac.sqrt();
        let angle = i as f32 * GOLDEN_ANGLE;
        let pos = Vec2::new(angle.cos() * radius, angle.sin() * radius);
        let mut e = Enemy::new(1000 + i as u64, pos, 220, 95.0, role);
        e.prev_pos = pos - Vec2::new(angle.cos() * 2.0, angle.sin() * 2.0);
        e.vel = Vec2::new(-angle.sin() * 110.0, angle.cos() * 110.0);
        e.seed = (i as f32) * 0.73;
        e.t = 3.0 + (i as f32) * 0.1;

        if i % 5 == 0 {
            e.is_elite = true;
            e.elite_affix = ELITE_AFFIXES[(i / 5) % ELITE_AFFIXES.len()].to_string();
        }
        if i % 7 == 0 {
            e.hit_flash_timer = 0.08;
        }
        match role {
            "bomber" => {
                e.ai.sub_state = EnemySubState::BomberWindup;
                e.ai.sub_timer = 0.35;
                e.ai.move_target = pos + Vec2::new(40.0, -30.0);
            }
            "sniper" => {
                e.ai.sub_state = EnemySubState::SniperWindup;
                e.ai.sub_timer = 0.22;
                e.ai.sniper_aim = Vec2::new(20.0, -10.0);
            }
            "charger" if i % 2 == 0 => {
                e.ai.sub_state = EnemySubState::ChargerCharging;
                e.ai.charger_dashing = true;
                e.ai.charge_dir = (-pos).normalized();
            }
            "flyer" if i % 2 == 1 => {
                e.ai.sub_state = EnemySubState::FlyerDashing;
            }
            "tank" if i % 2 == 0 => {
                e.ai.push_t = 0.45;
                e.ai.burst_shots_left = 1;
            }
            "engineer" => {
                e.ai.sub_state = EnemySubState::EngineerWindup;
                e.ai.engineer_bolt_mode = i % 2 == 0;
                e.ai.support_pulse = 0.55;
            }
            "egg_sac" => {
                e.ai.hatch_timer = 0.8;
                e.ai.max_hatch_timer = 3.0;
            }
            _ => {
                if i % 3 == 0 {
                    e.ai.dodge_active_left = 0.2;
                    e.ai.dodge_direction = Vec2::new(-angle.sin(), angle.cos());
                }
            }
        }
        state.enemies.push(e);
    }

    let mut boss = Enemy::new(9999, Vec2::new(80.0, -60.0), 4000, 75.0, boss_kind);
    boss.ai.phase = 2;
    boss.ai.rage = true;
    boss.ai.sub_state = EnemySubState::EclipseTotalityWindup;
    boss.ai.sub_timer = 0.4;
    boss.t = 5.0;
    state.enemies.push(boss);

    state.arena_cages.push(ArenaCage {
        owner_id: 9999,
        source: boss_kind.to_string(),
        center: Vec2::ZERO,
        start_radius: 260.0,
        target_radius: 220.0,
        current_radius: 240.0,
        warn_total: 0.6,
        warn_left: 0.0,
        ttl: 5.0,
        escaped: false,
    });
    state.gravity_fields.push(GravityField {
        owner_id: 9999,
        source: boss_kind.to_string(),
        center: Vec2::new(60.0, -40.0),
        pull_strength: 72.0,
        safe_angle_rad: 0.3,
        safe_half_arc_rad: 0.45,
        angular_vel_rad_s: 0.3,
        warn_total: 0.9,
        warn_left: 0.0,
        ttl: 4.0,
        outer_damage: 16,
        pulse_cd: 0.5,
    });
    state.boss_meteors.push(BossMeteor {
        owner_id: 9999,
        source: boss_kind.to_string(),
        pos: Vec2::new(-50.0, 40.0),
        radius: 58.0,
        damage: 25,
        warn_total: 1.0,
        warn_left: 0.4,
        color: [165, 118, 255],
    });
    state.refraction_nodes.push(RefractionNode {
        id: 1,
        owner_id: 9999,
        source: "boss_laser".to_string(),
        pos: Vec2::new(-120.0, -70.0),
        target_pos: Vec2::new(-120.0, -70.0),
        hp: 40,
        max_hp: 60,
        radius: 18.0,
        ttl: 5.0,
        active_angles_deg: [0.0, 120.0, 240.0],
        fire_cd: 1.0,
        fired_beams: false,
    });
    state.phalanx_spears.push(PhalanxSpear {
        id: 1,
        owner_id: 9999,
        source: "boss_womb_core".to_string(),
        pos: Vec2::new(40.0, 110.0),
        dir: Vec2::new(0.0, -1.0),
        orbit_offset: Vec2::ZERO,
        stage_delay: 0.0,
        lock_total: 0.24,
        lock_left: 0.1,
        speed: 420.0,
        damage: 20,
        embed_as_stake: true,
        stake_target: Vec2::ZERO,
        launched: false,
        ttl: 3.0,
    });
    for k in 0..4 {
        let a = k as f32 * 1.57;
        state.traps.push(Trap {
            pos: Vec2::new(a.cos() * 140.0, a.sin() * 140.0),
            radius: 26.0,
            damage: 15,
            ttl: 4.0,
            armed_delay: 0.0,
            kind: if k % 2 == 0 {
                "molten_pool".to_string()
            } else {
                "nexus_stake".to_string()
            },
            t: 0.5,
            landed: true,
            source: "boss_trapmaster".to_string(),
        });
    }

    for i in 0..40 {
        let a = i as f32 * 0.157;
        let kind = match i % 5 {
            0 => "egg_pod",
            1 => "slag_boulder",
            2 => "boomerang_lance",
            3 => "spear",
            _ => "arc_bolt",
        };
        let src = match i % 3 {
            0 => "boss",
            1 => "tank",
            _ => "engineer",
        };
        state.projectiles.push(
            Projectile::new(
                Vec2::new(a.cos() * 150.0, a.sin() * 150.0),
                Vec2::new(-a.sin() * 180.0, a.cos() * 180.0),
                12,
                2.5,
                "enemy",
                kind,
            )
            .with_source(src),
        );
    }

    let mut world = WorldRenderer::new();
    world.reset(&state);
    for i in 0..20 {
        let a = i as f32 * 0.314;
        let pos = Vec2::new(a.cos() * (spread_radius * 0.65), a.sin() * (spread_radius * 0.65));
        world.particles.emit(pos, [255, 160, 64], 10, 80.0, 1.5, 3.0, None, std::f32::consts::TAU, false);
    }

    (state, world)
}

fn bench(name: &str, spread_radius: f32, boss_kind: &str) {
    let (mut state, mut world) = build_scene(spread_radius, boss_kind);
    let mut world_alpha = SdfBatch::with_capacity(16_384);
    let mut world_add = SdfBatch::with_capacity(16_384);
    let mut ui_alpha = SdfBatch::with_capacity(2048);
    let mut ui_text = TextBatch::default();

    for f in 0..WARMUP_FRAMES {
        state.time = 12.5 + f as f32 * (1.0 / 60.0);
        world_alpha.clear();
        world_add.clear();
        ui_alpha.clear();
        ui_text.clear();
        world.draw_world(
            &state,
            0.5,
            VIEW_W,
            VIEW_H,
            Vec2::new(1.0, 0.0),
            None,
            true,
            &mut world_alpha,
            &mut world_add,
            &mut ui_alpha,
            &mut ui_text,
            1.0,
        );
    }

    let mut samples_us = Vec::with_capacity(MEASURED_FRAMES);
    let mut total_alpha = 0usize;
    let mut total_add = 0usize;
    let mut hash: u64 = 14695981039346656037;

    for f in 0..MEASURED_FRAMES {
        state.time = 13.0 + f as f32 * (1.0 / 60.0);
        world_alpha.clear();
        world_add.clear();
        ui_alpha.clear();
        ui_text.clear();

        let t0 = Instant::now();
        world.draw_world(
            &state,
            0.5,
            VIEW_W,
            VIEW_H,
            Vec2::new(1.0, 0.0),
            None,
            true,
            &mut world_alpha,
            &mut world_add,
            &mut ui_alpha,
            &mut ui_text,
            1.0,
        );
        samples_us.push(t0.elapsed().as_secs_f64() * 1_000_000.0);
        total_alpha += world_alpha.instances.len();
        total_add += world_add.instances.len();
        hash ^= (world_alpha.instances.len() as u64).wrapping_mul(1099511628211);
        hash = hash.rotate_left(7) ^ (world_add.instances.len() as u64);
    }

    samples_us.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let pct = |p: f64| -> f64 {
        let idx = ((samples_us.len() - 1) as f64 * p).round() as usize;
        samples_us[idx]
    };
    println!(
        "{name}: median={:.1} us, p95={:.1} us, p99={:.1} us, max={:.1} us | avg_alpha={}, avg_add={}, hash={hash:016x}",
        pct(0.50),
        pct(0.95),
        pct(0.99),
        samples_us[samples_us.len() - 1],
        total_alpha / MEASURED_FRAMES,
        total_add / MEASURED_FRAMES,
    );
}

fn main() {
    println!("PLOUTO render CPU benchmark ({VIEW_W}x{VIEW_H}, warmup={WARMUP_FRAMES}, measured={MEASURED_FRAMES})");
    bench("dense-64-onscreen-plus-boss", 260.0, "boss_eclipse_archon");
    bench("spread-64-arena-plus-boss", 760.0, "boss_thunder");
}
