//! Headless screenshot tool: renders real gameplay and menus to PNG without opening a window.
//!
//! cargo run --release -p plouto_rs --example capture_frames -- <out_dir> <scene> [args]
//!   run <seconds> <every> [wave] [seed] [map]   bot plays a run, one PNG every N seconds
//!   moments                                Focus, boss break and boss death stages
//!   vfx_lab                                the raw effect materials from render/vfx.rs
//!   vfx_events | vfx_states [filter]       close-ups of every effect, several moments each
//!   perf                                   average frame time of a busy wave
//!   boss <behavior> <phase 0-2>           six frames across one boss phase, as a sheet
//!   power [icons|pickups|fx]               the power system's icons, pickups and world effects
//!   menu | hangar | guide | settings | pause | gameover | draft
use plouto_rs::render::bloom::{BloomPostProcess, PostFxUniform};
use plouto_rs::render::sdf::{linear_rgba, SdfBatch, SdfRenderer};
use plouto_rs::render::text::{AlignX, AlignY, FontId, TextBatch, TextRenderer};
use plouto_rs::render::vfx::CometStyle;
use plouto_rs::render::world::{WorldPostState, WorldRenderer};
use plouto_rs::save::settings::UserSettings;
use plouto_rs::sim::enemy::Enemy;
use plouto_rs::sim::hazards::{
    BossMeteor, GravityField, LaserBeam, ShockRing, ThunderLine, Trap, UltraWave,
};
use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::objectives::{ArenaObjective, CaptureRing};
use plouto_rs::sim::powerup::PowerUp;
use plouto_rs::sim::projectile::Projectile;
use plouto_rs::sim::state::{RunSetup, SimEvent, SimInput, SimState};
use plouto_rs::sim::step::{
    apply_boss_perm_reward, apply_boss_temp_reward, apply_mutation_choice, step,
};
use plouto_rs::ui::boss_reward::BossRewardScreen;
use plouto_rs::ui::hangar::HangarScreen;
use plouto_rs::ui::hud::HudState;
use plouto_rs::ui::screens::{
    GameOverScreen, GuideScreen, MenuScreen, PauseScreen, SettingsScreen,
};

const W: u32 = 1280;
const H: u32 = 720;
/// The "ui" scene renders at other sizes too.
static SIZE: std::sync::OnceLock<(u32, u32)> = std::sync::OnceLock::new();

fn size() -> (u32, u32) {
    SIZE.get().copied().unwrap_or((W, H))
}
const DT: f32 = 1.0 / 60.0;

struct Shot {
    device: wgpu::Device,
    queue: wgpu::Queue,
    bloom: BloomPostProcess,
    sdf: SdfRenderer,
    text: TextRenderer,
    tex: wgpu::Texture,
    buf: wgpu::Buffer,
    wa: SdfBatch,
    wb: SdfBatch,
    ua: SdfBatch,
    ub: SdfBatch,
    ut: TextBatch,
    time: f32,
    /// Off while benchmarking, so the pixel copy does not count.
    readback: bool,
}

impl Shot {
    fn new() -> Self {
        let (vw, vh) = size();
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .expect("graphics adapter");
        eprintln!("{}", adapter.get_info().name);
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default(), None)).expect("device");
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let bloom = BloomPostProcess::new(&device, format, vw, vh);
        let sdf = SdfRenderer::new(&device, bloom.hdr_format, format, vw, vh);
        let text = TextRenderer::new(&device, format).expect("fonts");
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("capture"),
            size: wgpu::Extent3d {
                width: vw,
                height: vh,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (vw * vh * 4) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self {
            device,
            queue,
            bloom,
            sdf,
            text,
            tex,
            buf,
            wa: SdfBatch::default(),
            wb: SdfBatch::default(),
            ua: SdfBatch::default(),
            ub: SdfBatch::default(),
            ut: TextBatch::default(),
            time: 0.0,
            readback: true,
        }
    }

    fn clear(&mut self) {
        self.wa.clear();
        self.wb.clear();
        self.ua.clear();
        self.ub.clear();
        self.ut.clear();
    }

    fn submit(&mut self, world: &WorldRenderer, post: WorldPostState) -> Vec<u8> {
        let (vw, vh) = size();
        let view = self.tex.create_view(&Default::default());
        let (ha, hb, a, b) = self.sdf.prepare_buffers(
            &self.device, &self.queue, vw, vh, &self.wa, &self.wb, &self.ua, &self.ub,
        );
        let mut enc = self.device.create_command_encoder(&Default::default());
        let clear = wgpu::Color { r: 0.005, g: 0.008, b: 0.018, a: 1.0 };
        self.sdf.record_world_pass(&self.bloom.hdr_view, ha, hb, &mut enc, clear);
        let fl = &world.particles.flashes;
        let fx = PostFxUniform {
            time: self.time,
            fx_strength: 1.0,
            combat_intensity: post.combat_intensity,
            low_hp_danger: post.low_hp_danger,
            boss_active: post.boss_active,
            hit_flash: fl.hit_flash,
            ultra_flash: fl.ultra_flash,
            dash_pulse: fl.dash_pulse,
            boost_pulse: fl.boost_pulse,
            boss_flash: fl.boss_flash,
            threshold: 0.72,
            bloom_intensity: 0.62,
            is_srgb_output: 1.0,
            focus: post.focus,
            shocks: post.shocks,
            ..PostFxUniform::default()
        };
        self.bloom.execute(&self.device, &self.queue, &mut enc, &view, fx);
        self.sdf.record_ui_pass(&view, ha + hb, a, b, &mut enc);
        self.text.prepare_and_record(&self.device, &self.queue, vw, vh, &self.ut, &view, &mut enc);
        if !self.readback {
            self.queue.submit(Some(enc.finish()));
            self.device.poll(wgpu::Maintain::Wait);
            return Vec::new();
        }
        enc.copy_texture_to_buffer(
            self.tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &self.buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(vw * 4),
                    rows_per_image: Some(vh),
                },
            },
            self.tex.size(),
        );
        self.queue.submit(Some(enc.finish()));
        let slice = self.buf.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        self.device.poll(wgpu::Maintain::Wait);
        let out = slice.get_mapped_range().to_vec();
        self.buf.unmap();
        out
    }

    fn world_frame(&mut self, sim: &SimState, world: &mut WorldRenderer, hud: &HudState) -> Vec<u8> {
        let (vw, vh) = size();
        self.clear();
        self.time = sim.time;
        let aim = nearest(sim)
            .map(|p| (p - sim.player.pos).normalized())
            .unwrap_or(Vec2::new(1.0, 0.0));
        let post = world.draw_world(
            sim, 1.0, vw as f32, vh as f32, aim, None, true, &mut self.wa, &mut self.wb,
            &mut self.ua, &mut self.ut, 1.0,
        );
        hud.draw_with_badges(
            sim,
            world.particles.banners.front(),
            vw,
            vh,
            &mut self.ua,
            Some(&mut self.ub),
            &mut self.ut,
            &self.text.fonts,
        );
        self.submit(world, post)
    }
}

fn save(path: &str, w: u32, h: u32, rgba: &[u8]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).expect("png file"));
    let mut enc = png::Encoder::new(file, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgba).unwrap();
    println!("{path}");
}

fn sheet(path: &str, frames: &[Vec<u8>], cols: u32) {
    let rows = (frames.len() as u32).div_ceil(cols);
    let mut out = vec![0u8; (W * cols * H * rows * 4) as usize];
    for (i, f) in frames.iter().enumerate() {
        let (cx, cy) = (i as u32 % cols, i as u32 / cols);
        for y in 0..H {
            let src = (y * W * 4) as usize;
            let dst = (((cy * H + y) * W * cols + cx * W) * 4) as usize;
            out[dst..dst + (W * 4) as usize].copy_from_slice(&f[src..src + (W * 4) as usize]);
        }
    }
    save(path, W * cols, H * rows, &out);
}

fn nearest(sim: &SimState) -> Option<Vec2> {
    sim.enemies
        .iter()
        .filter(|e| !e.is_dead && e.hp > 0)
        .min_by(|a, b| {
            (a.pos - sim.player.pos)
                .length_squared()
                .total_cmp(&(b.pos - sim.player.pos).length_squared())
        })
        .map(|e| e.pos)
}

fn bot(sim: &SimState, frame: usize) -> SimInput {
    let radial = sim.player.pos.normalized();
    let orbit = Vec2::new((sim.time * 0.7).cos(), (sim.time * 0.7).sin());
    let edge = if sim.player.pos.length() > sim.room_radius * 0.6 {
        -radial
    } else {
        Vec2::ZERO
    };
    let target = nearest(sim).unwrap_or(sim.player.pos + Vec2::new(180.0, 0.0));
    let to = target - sim.player.pos;
    let steer = if to.length() < 150.0 { -to.normalized() } else { to.normalized() * 0.4 };
    SimInput {
        move_dir: (orbit * 0.7 + edge + steer).normalized(),
        aim_world: target,
        fire_held: true,
        dash_pressed: frame % 170 == 0 && frame > 0,
        ultra_pressed: frame % 400 == 0,
        ..SimInput::default()
    }
}

fn tick(sim: &mut SimState, world: &mut WorldRenderer, hud: &mut HudState, frame: usize) {
    if let Some(offer) = sim.pending_boss_reward.clone() {
        if let Some(r) = offer.temp_options.first() {
            apply_boss_temp_reward(sim, r.key, r.duration);
        }
        if let Some(r) = offer.perm_options.first() {
            apply_boss_perm_reward(sim, r.key);
        }
    }
    let key = sim
        .pending_mutation_offer
        .as_ref()
        .and_then(|o| o.options.first().map(|m| m.key));
    if let Some(key) = key {
        apply_mutation_choice(sim, key);
    }
    let input = bot(sim, frame);
    world.capture_prev(sim);
    let events = step(sim, &input, DT);
    world.on_step_post(sim, &events, W as f32, H as f32);
    world.tick_visual_dt(DT);
    world.update_camera(sim, W as f32, H as f32, None, DT);
    hud.update(sim, DT);
}

/// A late-game ship with a full build and every timed badge running.
fn rich_sim() -> SimState {
    let (w, h) = size();
    let mut sim = SimState::new(RunSetup { view_w: w, view_h: h, ..RunSetup::default() });
    sim.wave = 24;
    sim.wave_active = true;
    sim.time = 100.0;
    sim.level = 29;
    sim.xp_next = plouto_rs::sim::mutations::xp_threshold_for_level(29);
    sim.xp = sim.xp_next * 2 / 3;
    sim.player.max_hp = 340;
    sim.player.hp = 251;
    sim.player.shield = 45;
    for def in plouto_rs::sim::mutations::MUTATIONS {
        for _ in 0..if def.key == "scavenger" { 1 } else { 3 } {
            sim.mutations.add_stack(def.key);
        }
    }
    for (i, evo) in plouto_rs::sim::mutations::EVOLUTIONS.iter().enumerate() {
        if i % 2 == 0 {
            sim.mutations.add_stack(evo.def.key);
        }
    }
    for (i, core) in plouto_rs::sim::mutations::CORES.iter().enumerate() {
        for _ in 0..[10, 6, 4, 7, 2, 5][i] {
            sim.mutations.add_stack(core.key);
        }
    }
    let until = sim.time + 20.0;
    let p = &mut sim.player;
    for t in [
        &mut p.laser_until, &mut p.vortex_until, &mut p.drone_until, &mut p.ricochet_until,
        &mut p.homing_until, &mut p.time_slow_until, &mut p.magnet_until,
        &mut p.infinite_boost_until, &mut p.aegis_until,
    ] {
        *t = until;
    }
    for (surge, tier) in [(&mut p.surge_damage, 3), (&mut p.surge_fire, 2), (&mut p.surge_speed, 1)] {
        surge.tier = tier;
        surge.until = until;
    }
    p.weapon_base = Some(p.current_weapon.clone());
    p.current_weapon = plouto_rs::sim::weapons::get_weapon("plasma");
    p.weapon_until = until;
    p.weapon_mastery.insert("plasma".into(), 4);
    sim.repulsor.charges = 2;
    sim.chain.activate(sim.time, 12.0);
    sim
}

fn ui_scene(dir: &str, shot: &mut Shot, world: &mut WorldRenderer) {
    use plouto_rs::sim::mutations::{mutation_def, MutationOffer, Rarity};
    let (w, h) = size();
    let tag = format!("{w}x{h}");
    let mut sim = rich_sim();

    // HUD with a boss that is shrugging off a burst.
    let mut boss = Enemy::new(sim.alloc_id(), Vec2::new(150.0, 0.0), 21000, 75.0, "boss_brute");
    boss.ai.boss_initialized = true;
    boss.ai.boss_max_hp = 30000;
    boss.ai.burst_heat = 0.5;
    boss.t = 9.0;
    sim.enemies.push(boss);
    let mut hud = HudState::new();
    world.reset(&sim);
    (0..30).for_each(|_| hud.update(&sim, DT));
    let px = shot.world_frame(&sim, world, &hud);
    save(&format!("{dir}/hud_{tag}.png"), w, h, &px);

    let menu_frame = |shot: &mut Shot, world: &mut WorldRenderer, name: &str, draw: &dyn Fn(&mut Shot)| {
        shot.clear();
        world.draw_menu_backdrop(&mut shot.wa, &mut shot.wb, w as f32, h as f32, DT, false);
        draw(shot);
        let px = shot.submit(world, WorldPostState::default());
        save(&format!("{dir}/{name}_{tag}.png"), w, h, &px);
    };

    let mut pause = PauseScreen::new();
    pause.open();
    pause.set_sim(Some(&sim));
    (0..30).for_each(|_| pause.update(DT, w, h, false));
    let draw_pause = |pause: &PauseScreen, shot: &mut Shot| {
        pause.draw(&mut shot.ua, &mut shot.ub, &mut shot.ut, &shot.text.fonts, w, h, false);
    };
    menu_frame(shot, world, "pause", &|shot| draw_pause(&pause, shot));
    // Small screens: the third button flips to the build page.
    pause.on_key(-1, false, false);
    pause.on_key(0, true, false);
    menu_frame(shot, world, "pause_page2", &|shot| draw_pause(&pause, shot));

    let offer = |level: i32, keys: [&str; 3], rarities: [Rarity; 3]| MutationOffer {
        options: keys.iter().map(|k| mutation_def(k).unwrap()).collect(),
        rarities: rarities.to_vec(),
        triggered_level: level,
    };
    let fresh = SimState::new(RunSetup::default());
    let mut some = fresh.mutations.clone();
    ["executioner", "executioner", "executioner", "slipstream", "core_thruster", "core_thruster", "core_thruster", "core_thruster", "aegis_weave"]
        .iter()
        .for_each(|k| {
            some.add_stack(k);
        });
    for (name, o) in [
        ("draft_milestone", offer(30, ["evo_reaper_protocol", "aegis_weave", "core_thruster"], [Rarity::Common, Rarity::Rare, Rarity::Epic])),
        ("draft", offer(7, ["cryo_rounds", "scavenger", "core_precision"], [Rarity::Common, Rarity::Rare, Rarity::Epic])),
    ] {
        let mut screen = BossRewardScreen::new();
        screen.rerolls_left = 1;
        screen.open_mutation_draft(&o, &some);
        (0..90).for_each(|_| screen.update(DT, w, h, false));
        menu_frame(shot, world, name, &|shot| {
            screen.draw(&mut shot.ua, &mut shot.ub, &mut shot.ut, &shot.text.fonts, w, h, false);
        });
    }

    let mut settings = SettingsScreen::new(UserSettings::default(), true, true);
    (0..60).for_each(|_| settings.update(DT, w, h));
    menu_frame(shot, world, "settings", &|shot| {
        settings.draw(&mut shot.ua, &mut shot.ub, &mut shot.ut, w, h);
    });

    for (name, tab_key, pages) in [("powerups", 1, 6), ("basics", 2, 2), ("systems", 3, 4)] {
        let mut guide = GuideScreen::new();
        guide.open();
        (0..tab_key).for_each(|_| {
            guide.on_key(0, true, false, w, h, false);
        });
        (0..60).for_each(|_| guide.update(DT, w, h, false));
        for page in 0..pages {
            let wanted = match (name, page) {
                ("powerups", 0 | 4 | 5) | ("systems", 0) | ("basics", 1) => true,
                _ => false,
            };
            if wanted {
                menu_frame(shot, world, &format!("guide_{name}{page}"), &|shot| {
                    guide.draw(&mut shot.ua, &mut shot.ub, &mut shot.ut, &shot.text.fonts, w, h, false);
                });
            }
            guide.on_key(1, false, false, w, h, false);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = args.first().cloned().unwrap_or_else(|| "capture".into());
    std::fs::create_dir_all(&dir).unwrap();
    let scene = args.get(1).map(String::as_str).unwrap_or("run");
    let num = |i: usize, d: f32| args.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(d);
    if scene == "ui" {
        let _ = SIZE.set((num(2, W as f32) as u32, num(3, H as f32) as u32));
    }
    let mut shot = Shot::new();
    let mut world = WorldRenderer::new();
    let mut hud = HudState::new();
    match scene {
        "run" => {
            let (secs, every, wave) = (num(2, 60.0), num(3, 10.0), num(4, 1.0) as i32);
            let mut sim = SimState::new(RunSetup {
                seed: num(5, 7.0) as u64,
                view_w: W,
                view_h: H,
                map_type: args.get(6).cloned().unwrap_or_else(|| "circle".into()),
                ..RunSetup::default()
            });
            sim.wave = wave;
            sim.player.max_hp = 100_000;
            sim.player.hp = 72_000;
            world.reset(&sim);
            let step_n = (every / DT) as usize;
            for f in 1..=(secs / DT) as usize {
                tick(&mut sim, &mut world, &mut hud, f);
                if f % step_n == 0 {
                    let px = shot.world_frame(&sim, &mut world, &hud);
                    save(&format!("{dir}/run_w{:02}_{:05}.png", sim.wave, f), W, H, &px);
                }
            }
        }
        "boss" => {
            let kind = args.get(2).cloned().unwrap_or_else(|| "boss_thunder".into());
            let phase = num(3, 0.0) as i32;
            let mut sim = SimState::new(RunSetup { view_w: W, view_h: H, ..RunSetup::default() });
            sim.wave = 10;
            sim.wave_active = true;
            sim.player.max_hp = 100_000;
            sim.player.hp = 72_000;
            sim.player.damage = 1;
            sim.player.pos = Vec2::new(-150.0, 0.0);
            let hp = [30000, 15000, 8000][phase.clamp(0, 2) as usize];
            let mut boss = Enemy::new(sim.alloc_id(), Vec2::new(150.0, 0.0), hp, 75.0, &kind);
            boss.ai.boss_initialized = true;
            boss.ai.boss_max_hp = 30000;
            boss.ai.phase = phase;
            sim.enemies.push(boss);
            world.reset(&sim);
            let mut frames = Vec::new();
            for f in 1..=840 {
                tick(&mut sim, &mut world, &mut hud, f);
                if f % 140 == 0 {
                    frames.push(shot.world_frame(&sim, &mut world, &hud));
                }
            }
            sheet(&format!("{dir}/{kind}_p{phase}.png"), &frames, 2);
        }
        "moments" => {
            // Focus, a broken boss, then the stages of a boss death.
            let mut frames = Vec::new();
            let mut sim = SimState::new(RunSetup { view_w: W, view_h: H, ..RunSetup::default() });
            sim.wave = 10;
            sim.wave_active = true;
            sim.player.max_hp = 100;
            sim.player.hp = 64;
            for (key, n) in [("chain_arc", 3), ("shock_nova", 1), ("orbit_blades", 2)] {
                (0..n).for_each(|_| {
                    sim.mutations.add_stack(key);
                });
            }
            let mut boss = Enemy::new(sim.alloc_id(), Vec2::new(150.0, 0.0), 30000, 75.0, "boss_thunder");
            boss.ai.boss_initialized = true;
            boss.ai.boss_max_hp = 30000;
            sim.enemies.push(boss);
            world.reset(&sim);
            (1..200).for_each(|f| tick(&mut sim, &mut world, &mut hud, f));
            sim.player.pos = Vec2::new(-60.0, 40.0);
            sim.focus.focus_until = sim.time + 0.8;
            (0..8).for_each(|f| tick(&mut sim, &mut world, &mut hud, f + 1));
            frames.push(shot.world_frame(&sim, &mut world, &hud));
            sim.enemies[0].ai.break_gauge.fill = 0.9999;
            for f in 1..70 {
                tick(&mut sim, &mut world, &mut hud, f);
                if sim.enemies[0].ai.break_gauge.breaks > 0 && f % 10 == 0 {
                    break;
                }
            }
            (1..24).for_each(|f| tick(&mut sim, &mut world, &mut hud, f));
            frames.push(shot.world_frame(&sim, &mut world, &hud));
            sim.enemies[0].hp = 1;
            for f in 1..120 {
                tick(&mut sim, &mut world, &mut hud, f);
                if sim.enemies.is_empty() {
                    break;
                }
            }
            for skip in [12, 18, 36, 48] {
                (1..=skip).for_each(|f| tick(&mut sim, &mut world, &mut hud, f));
                frames.push(shot.world_frame(&sim, &mut world, &hud));
            }
            sheet(&format!("{dir}/moments.png"), &frames, 2);
        }
        "vfx_lab" => {
            // Every material on the real floor: one row each, progress left to right.
            let c = |rgb, a| linear_rgba(rgb, a, 1.0);
            let (red, cyan, gold, acid, violet) =
                ([255, 96, 50], [110, 225, 255], [255, 205, 100], [150, 235, 60], [175, 110, 255]);
            let sim = SimState::new(RunSetup { view_w: W, view_h: H, ..RunSetup::default() });
            world.reset(&sim);
            let mut frames = Vec::new();
            for page in 0..2 {
                shot.clear();
                let mut trash = (SdfBatch::default(), TextBatch::default());
                let post = world.draw_world(
                    &sim, 1.0, W as f32, H as f32, Vec2::new(1.0, 0.0), None, false, &mut shot.wa,
                    &mut shot.wb, &mut trash.0, &mut trash.1, 1.0,
                );
                for i in 0..8 {
                    let p = i as f32 / 7.5;
                    let (t, s) = (i as f32 * 0.21, i as f32 * 0.137);
                    let x = 90.0 + i as f32 * 157.0;
                    let (a, b) = (&mut shot.wa, &mut shot.wb);
                    if page == 0 {
                        a.fireball([x, 640.0], 58.0, p, s, c(red, 255));
                        a.fireball([x, 520.0], 46.0, p, s + 0.4, c(violet, 255));
                        a.scorch([x, 420.0], 70.0, p, 1.0, s, c(red, 255));
                        a.smoke([x, 330.0], 46.0, p, s, c([96, 92, 104], 235));
                        b.blast_ring([x, 240.0], 20.0 + 50.0 * p, p, 0.05, s, c(gold, 255));
                        b.star_flash([x, 150.0], 60.0, p, 0.3, 0.6, c(gold, 255));
                        a.flame([x, 30.0], 22.0, 66.0, 1.0, t, s, c(red, 255));
                    } else {
                        let l = [x - 55.0, 660.0];
                        b.lightning(l, [x + 60.0, 640.0], 2.2, p * 0.7, t, s, c(cyan, 255));
                        a.energy_beam([x - 60.0, 575.0], [x + 60.0, 575.0], 9.0, 1.0 - p * 0.6, t, s, c(red, 255));
                        let style = [CometStyle::Friendly, CometStyle::Hostile, CometStyle::Plasma, CometStyle::Spark][i % 4];
                        a.comet([x + 20.0, 510.0], [x - 40.0, 510.0], 8.0, style, t, s, c(if i < 4 { gold } else { red }, 255));
                        a.molten_pool([x, 440.0], 62.0, 0.4 + p * 0.6, t, s, c(red, 255));
                        a.acid_pool([x, 365.0], 62.0, 0.4 + p * 0.6, t, s, c(acid, 255));
                        b.sigil([x, 285.0], 70.0, p, i % 2 == 0, t, c(gold, 255));
                        a.danger_zone([x, 200.0], 70.0, p, if i == 7 { 1.0 } else { 0.0 }, t, c(red, 255));
                        if i < 3 {
                            b.bubble([x, 90.0], 48.0, 1.0, i as f32 * 0.4, 0.6, t, c(cyan, 255));
                        } else if i < 5 {
                            b.vortex([x, 90.0], 74.0, 1.8, t, c(violet, 255));
                        } else if i < 7 {
                            a.black_hole([x, 90.0], 74.0, 1.4, t, c(violet, 255));
                        } else {
                            b.light_pillar([x, 30.0], 22.0, 120.0, t, s, c(cyan, 255));
                        }
                    }
                }
                frames.push(shot.submit(&world, post));
            }
            sheet(&format!("{dir}/vfx_lab.png"), &frames, 1);
        }
        "power" => power_sheets(&mut shot, &dir, args.get(2).map(String::as_str).unwrap_or("")),
        "vfx_events" | "vfx_states" => {
            const CW: u32 = 320;
            const CH: u32 = 200;
            let (w, h) = (W as f32, H as f32);
            let fresh = || {
                let mut sim = SimState::new(RunSetup { view_w: W, view_h: H, ..RunSetup::default() });
                sim.wave_active = true;
                sim.time = 20.0;
                sim.player.pos = Vec2::new(-1500.0, 0.0);
                sim
            };
            // Draws the world with the camera on `focus` and returns the centre of the frame.
            let cell = |shot: &mut Shot, sim: &SimState, world: &mut WorldRenderer, focus: Vec2, label: &str| {
                world.cam_world = focus;
                shot.clear();
                shot.time = sim.time;
                let post = world.draw_world(
                    sim, 1.0, w, h, Vec2::new(1.0, 0.0), None, false, &mut shot.wa, &mut shot.wb,
                    &mut shot.ua, &mut shot.ut, 1.0,
                );
                shot.ut.clear();
                shot.ut.draw(
                    label, FontId::Bold, 13.0, (w - CW as f32) * 0.5 + 6.0, (h + CH as f32) * 0.5 - 8.0,
                    AlignX::Left, AlignY::Center, [235, 240, 255], 255, true,
                );
                let px = shot.submit(world, post);
                let (x0, y0) = ((W - CW) / 2, (H - CH) / 2);
                let mut out = Vec::with_capacity((CW * CH * 4) as usize);
                for y in y0..y0 + CH {
                    let a = ((y * W + x0) * 4) as usize;
                    out.extend_from_slice(&px[a..a + (CW * 4) as usize]);
                }
                out
            };
            let only = args.get(2).cloned().unwrap_or_default();
            let mut cells: Vec<Vec<u8>> = Vec::new();
            let cols;
            if scene == "vfx_events" {
                let o = Vec2::ZERO;
                let red = [255, 96, 70];
                let death = |b: &str, c: [u8; 3]| {
                    vec![
                        SimEvent::DeathExplosion { pos: o, color: c, behavior: b.into() },
                        SimEvent::KillBurst { pos: o, color: c, big: false },
                    ]
                };
                let list: Vec<(&str, Vec<SimEvent>)> = vec![
                    ("kill chaser", death("chaser", red)),
                    ("kill sniper", death("sniper", [190, 110, 255])),
                    ("kill spitter", death("spitter", [130, 230, 70])),
                    ("kill swarm", death("swarm", [235, 90, 200])),
                    ("kill tank", death("tank", [190, 200, 110])),
                    ("kill engineer", death("engineer", [90, 240, 200])),
                    ("kill egg sac", death("egg_sac", [190, 110, 210])),
                    ("bomb blast", vec![SimEvent::DeathExplosion { pos: o, color: [255, 150, 60], behavior: "bomber_blast".into() }]),
                    ("elite burst", vec![SimEvent::KillBurst { pos: o, color: [255, 215, 90], big: true }]),
                    ("hit", vec![SimEvent::HitParticles { pos: o, color: red }]),
                    ("crit", vec![SimEvent::CritSpark(o)]),
                    ("shield hit", vec![SimEvent::ShieldHit { pos: o, absorbed: 10 }]),
                    ("perfect dodge", vec![SimEvent::PerfectDodge { pos: o }]),
                    ("boss broken", vec![SimEvent::BossBroken { pos: o, color: [255, 200, 90] }]),
                    ("boss signature", vec![SimEvent::BossSignature { pos: o, name: "", color: [255, 130, 60] }]),
                    ("evolution", vec![SimEvent::EvolutionForged { pos: o, color: [255, 215, 110] }]),
                    ("teleport", vec![SimEvent::BossTeleport { from: Vec2::new(-60.0, 60.0), to: Vec2::new(60.0, -60.0), color: [120, 220, 255] }]),
                    ("flak", vec![SimEvent::FlakDetonation(o)]),
                    ("shockwave", vec![SimEvent::Shockwave { pos: o, color: [120, 235, 255], max_radius: 110.0, ttl: 0.4 }]),
                    ("pickup", vec![SimEvent::PickupCollection { pos: o, color: [120, 255, 170] }, SimEvent::PickupRing { pos: o, color: [120, 255, 170] }]),
                    ("dash", vec![SimEvent::DashEffect { pos: o, dir: Vec2::new(0.7, -0.7), color: [120, 220, 255] }]),
                    ("muzzle", vec![SimEvent::MuzzleFlash { pos: o, dir: Vec2::new(0.7, -0.7) }]),
                    ("laser fx", vec![SimEvent::LaserBeamFx { start: Vec2::new(-80.0, 80.0), end: Vec2::new(80.0, -80.0), color: [255, 235, 140] }]),
                    ("tether", vec![SimEvent::TetherBeam { from: Vec2::new(-70.0, 70.0), to: Vec2::new(70.0, -70.0), color: [110, 232, 255] }]),
                    ("repulsor", vec![SimEvent::RepulsorBlast { pos: o, stunned_positions: vec![Vec2::new(50.0, 30.0)] }]),
                    ("ultra flash", vec![SimEvent::UltraFlash { pos: o, color: [255, 230, 170], radius: 220.0 }]),
                    ("boss death", vec![SimEvent::BossDeath(o, [255, 130, 70])]),
                ];
                cols = 6u32;
                for (label, events) in list.iter().filter(|(l, _)| l.contains(only.as_str())) {
                    let mut sim = fresh();
                    let mut world = WorldRenderer::new();
                    world.reset(&sim);
                    world.particles.handle_sim_events(events, false);
                    let mut f = 0;
                    for at in [1, 5, 11, 20, 36, 66] {
                        while f < at {
                            world.tick_visual_dt(DT);
                            sim.time += DT;
                            f += 1;
                        }
                        cells.push(cell(&mut shot, &sim, &mut world, Vec2::ZERO, &format!("{label} +{:.2}s", at as f32 * DT)));
                    }
                }
            } else {
                type Setup = Box<dyn Fn(&mut SimState)>;
                let shot_of = |owner: &'static str, kind: &'static str, weapon: &'static str, source: &'static str| -> Setup {
                    Box::new(move |s: &mut SimState| {
                        for (i, off) in [-40.0, 0.0, 40.0].iter().enumerate() {
                            let mut p = Projectile::new(
                                Vec2::new(*off, *off), Vec2::new(260.0, -260.0), 14, 1.2, owner, kind,
                            ).with_source(source);
                            p.weapon_name = weapon.into();
                            p.prev_pos = Some(p.pos - p.vel * DT);
                            p.flight_duration = 2.0;
                            p.is_crit = i == 2 && owner == "player";
                            s.projectiles.push(p);
                        }
                    })
                };
                let trap = |kind: &'static str, r: f32, t: f32| -> Setup {
                    Box::new(move |s: &mut SimState| {
                        let mut tr = Trap::new(Vec2::ZERO, r, 10, 3.0, 0.6, kind);
                        tr.t = t;
                        s.traps.push(tr);
                    })
                };
                let pick = |kind: &'static str| -> Setup {
                    Box::new(move |s: &mut SimState| s.powerups.push(PowerUp::new(Vec2::ZERO, kind, None)))
                };
                let me = |f: fn(&mut SimState)| -> Setup {
                    Box::new(move |s: &mut SimState| {
                        s.player.pos = Vec2::ZERO;
                        f(s);
                    })
                };
                let list: Vec<(&str, Setup)> = vec![
                    ("shot basic", shot_of("player", "bullet", "Basic Gun", "")),
                    ("shot missile", shot_of("player", "missile", "Heavy Cannon", "")),
                    ("shot plasma", shot_of("player", "plasma", "Plasma", "")),
                    ("shot railgun", shot_of("player", "railgun", "Hyper Railgun", "")),
                    ("shot spread", shot_of("player", "spread", "Spread Shot", "")),
                    ("shot flak", shot_of("player", "flak", "Flak Battery", "")),
                    ("shot mortar", shot_of("player", "mortar", "Siege Mortar", "")),
                    ("enemy bullet", shot_of("enemy", "bullet", "", "ranged")),
                    ("enemy plasma", shot_of("enemy", "plasma", "", "boss_brute")),
                    ("enemy spit", shot_of("enemy", "spit", "", "spitter")),
                    ("enemy bomb", shot_of("enemy", "bomb", "", "bomber")),
                    ("enemy disc", shot_of("enemy", "boomerang_lance", "", "ranged")),
                    ("enemy spear", shot_of("enemy", "spear", "", "boss_womb_core")),
                    ("enemy boulder", shot_of("enemy", "slag_boulder", "", "boss_brute")),
                    ("enemy egg", shot_of("enemy", "egg_pod", "", "boss_swarmqueen")),
                    ("enemy tank shell", shot_of("enemy", "bullet", "", "tank")),
                    ("mine", trap("mine", 28.0, 1.0)),
                    ("molten pool", trap("molten_pool", 48.0, 1.0)),
                    ("acid pool", trap("acid_pool", 40.0, 1.0)),
                    ("fire trail", Box::new(|s: &mut SimState| for i in 0..5 {
                        let k = (i as f32 - 2.0) * 27.0;
                        let mut t = Trap::new(Vec2::new(k, -k), 20.0, 5, 2.0, 0.1, "fire_trail");
                        t.t = 0.5;
                        s.traps.push(t);
                    })),
                    ("slam warn", trap("slam_warn", 70.0, 0.4)),
                    ("slam live", trap("slam", 70.0, 0.75)),
                    ("womb pulse", trap("womb_pulse", 70.0, 0.75)),
                    ("spike", trap("spike", 26.0, 1.0)),
                    ("nexus stake", trap("nexus_stake", 40.0, 0.3)),
                    ("boss meteor", Box::new(|s: &mut SimState| s.boss_meteors.push(BossMeteor {
                        owner_id: 9, source: "boss_abyss_gaze".into(), pos: Vec2::ZERO, radius: 58.0, damage: 9,
                        warn_total: 1.0, warn_left: 0.3, color: [175, 130, 255],
                    }))),
                    ("thunder live", Box::new(|s: &mut SimState| {
                        let mut t = ThunderLine::new(Vec2::new(-110.0, 110.0), Vec2::new(110.0, -110.0), 9, 14.0, 0.2, 0.7, [255, 235, 110], "enemy");
                        t.t = 0.75;
                        s.thunders.push(t);
                    })),
                    ("laser live", Box::new(|s: &mut SimState| {
                        let mut t = LaserBeam::new(Vec2::new(-110.0, 110.0), Vec2::new(110.0, -110.0), 9, 14.0, 0.2, 0.7, [255, 100, 255], "enemy");
                        t.t = 0.75;
                        s.lasers.push(t);
                    })),
                    ("player laser", Box::new(|s: &mut SimState| {
                        let mut t = LaserBeam::new(Vec2::new(-110.0, 110.0), Vec2::new(110.0, -110.0), 9, 20.0, 0.16, 0.0, [255, 230, 170], "player");
                        t.t = 0.02;
                        s.lasers.push(t);
                    })),
                    ("shock ring", Box::new(|s: &mut SimState| {
                        let mut r = ShockRing::new(9, "boss_brute", Vec2::ZERO, 420.0, 9);
                        r.radius = 80.0;
                        s.shock_rings.push(r);
                    })),
                    ("gravity field", Box::new(|s: &mut SimState| s.gravity_fields.push(GravityField {
                        owner_id: 9, source: "boss_eclipse_archon".into(), center: Vec2::ZERO, pull_strength: 72.0,
                        safe_angle_rad: 0.3, safe_half_arc_rad: 0.45, angular_vel_rad_s: 0.3, warn_total: 0.9,
                        warn_left: 0.0, ttl: 4.0, outer_damage: 9, pulse_cd: 0.5,
                    }))),
                    ("ultra wave", Box::new(|s: &mut SimState| s.ultra_waves.push(UltraWave {
                        pos: Vec2::ZERO, dir: Vec2::new(0.7, -0.7), speed: 640.0, half_width: 96.0, damage: 9,
                        boss_damage_frac: 0.5, ttl: 1.2, max_ttl: 1.6, hit_ids: vec![],
                    }))),
                    ("chain arc", Box::new(|s: &mut SimState| {
                        let t = s.time;
                        s.chain.spawn_arc(Vec2::new(-70.0, 70.0), Vec2::new(70.0, -70.0), t);
                    })),
                    ("capture ring", Box::new(|s: &mut SimState| s.objective = Some(ArenaObjective::CaptureRing(CaptureRing {
                        pos: Vec2::ZERO, radius: 70.0, progress: 0.5, elapsed: 3.0, ttl: 14.0,
                    })))),
                    ("player idle", me(|_| {})),
                    ("player boost", me(|s| {
                        s.player.is_boosting = true;
                        s.player.move_vel = Vec2::new(200.0, -200.0);
                    })),
                    ("player shield", me(|s| s.player.shield = 60)),
                    ("player shield full", me(|s| s.player.shield = 120)),
                    ("player lowhp", me(|s| { s.player.max_hp = 100; s.player.hp = 15; })),
                    ("player laseron", me(|s| s.player.laser_until = 999.0)),
                    ("vortex", me(|s| s.player.vortex_until = 99.0)),
                    ("repulsor ring", me(|s| {
                        let t = s.time - 0.15;
                        s.repulsor.spawn_ring(Vec2::ZERO, t);
                    })),
                    ("afterburn", Box::new(|s: &mut SimState| for i in 0..6 {
                        let k = (i as f32 - 2.5) * 20.0;
                        let t = s.time - i as f32 * 0.1;
                        s.afterburn.next_drop_at = 0.0;
                        s.afterburn.maybe_drop(Vec2::new(k, -k), t);
                    })),
                    ("blades + wingman", me(|s| for k in ["orbit_blades", "orbit_blades", "orbit_blades", "mini_drone"] {
                        s.mutations.add_stack(k);
                    })),
                    ("fever aura", me(|s| s.score.combo = 8.0)),
                    ("pickup heal", pick("heal")),
                    ("pickup shield", pick("shield")),
                    ("pickup damage", pick("damage")),
                    ("pickup speed", pick("speed")),
                    ("pickup firerate", pick("firerate")),
                    ("pickup boost", pick("boost")),
                    ("pickup weapon", pick("weapon")),
                    ("pickup drone", pick("drone")),
                    ("pickup magnet", pick("magnet")),
                    ("pickup ricochet", pick("ricochet")),
                    ("pickup homing", pick("homing")),
                    ("pickup chain", pick("chain")),
                    ("pickup repulsor", pick("repulsor")),
                    ("pickup laser", pick("laser")),
                    ("pickup vortex", pick("vortex")),
                    ("pickup time_slow", pick("time_slow")),
                    ("e chaser", Box::new(|s: &mut SimState| { let mut e = plouto_rs::sim::enemy::Enemy::new(77, Vec2::ZERO, 100, 80.0, "chaser"); e.ai.sub_state = plouto_rs::sim::enemy::EnemySubState::None; e.ai.sub_timer = 0.15; e.t = 5.0; e.ai.lunge_windup = 0.1; s.enemies.push(e); })),
                    ("e ranged", Box::new(|s: &mut SimState| { let mut e = plouto_rs::sim::enemy::Enemy::new(77, Vec2::ZERO, 100, 80.0, "ranged"); e.ai.sub_state = plouto_rs::sim::enemy::EnemySubState::None; e.ai.sub_timer = 0.15; e.t = 5.0; e.attack_cd = 0.05; s.enemies.push(e); })),
                    ("e sniper", Box::new(|s: &mut SimState| { let mut e = plouto_rs::sim::enemy::Enemy::new(77, Vec2::ZERO, 100, 80.0, "sniper"); e.ai.sub_state = plouto_rs::sim::enemy::EnemySubState::None; e.ai.sub_timer = 0.15; e.t = 5.0; e.attack_cd = 0.05; s.enemies.push(e); })),
                    ("e bomber", Box::new(|s: &mut SimState| { let mut e = plouto_rs::sim::enemy::Enemy::new(77, Vec2::ZERO, 100, 80.0, "bomber"); e.ai.sub_state = plouto_rs::sim::enemy::EnemySubState::BomberWindup; e.ai.sub_timer = 0.15; e.t = 5.0;  s.enemies.push(e); })),
                    ("e tank", Box::new(|s: &mut SimState| { let mut e = plouto_rs::sim::enemy::Enemy::new(77, Vec2::ZERO, 100, 80.0, "tank"); e.ai.sub_state = plouto_rs::sim::enemy::EnemySubState::None; e.ai.sub_timer = 0.15; e.t = 5.0; e.ai.push_t = 0.5; s.enemies.push(e); })),
                    ("e charger", Box::new(|s: &mut SimState| { let mut e = plouto_rs::sim::enemy::Enemy::new(77, Vec2::ZERO, 100, 80.0, "charger"); e.ai.sub_state = plouto_rs::sim::enemy::EnemySubState::ChargerCharging; e.ai.sub_timer = 0.15; e.t = 5.0;  s.enemies.push(e); })),
                    ("e spitter", Box::new(|s: &mut SimState| { let mut e = plouto_rs::sim::enemy::Enemy::new(77, Vec2::ZERO, 100, 80.0, "spitter"); e.ai.sub_state = plouto_rs::sim::enemy::EnemySubState::None; e.ai.sub_timer = 0.15; e.t = 5.0;  s.enemies.push(e); })),
                    ("e flyer", Box::new(|s: &mut SimState| { let mut e = plouto_rs::sim::enemy::Enemy::new(77, Vec2::ZERO, 100, 80.0, "flyer"); e.ai.sub_state = plouto_rs::sim::enemy::EnemySubState::FlyerWindup; e.ai.sub_timer = 0.15; e.t = 5.0;  s.enemies.push(e); })),
                    ("e engineer", Box::new(|s: &mut SimState| { let mut e = plouto_rs::sim::enemy::Enemy::new(77, Vec2::ZERO, 100, 80.0, "engineer"); e.ai.sub_state = plouto_rs::sim::enemy::EnemySubState::EngineerWindup; e.ai.sub_timer = 0.15; e.t = 5.0;  s.enemies.push(e); })),
                    ("e swarm", Box::new(|s: &mut SimState| { let mut e = plouto_rs::sim::enemy::Enemy::new(77, Vec2::ZERO, 100, 80.0, "swarm"); e.ai.sub_state = plouto_rs::sim::enemy::EnemySubState::None; e.ai.sub_timer = 0.15; e.t = 5.0;  s.enemies.push(e); })),
                    ("e egg_sac", Box::new(|s: &mut SimState| { let mut e = plouto_rs::sim::enemy::Enemy::new(77, Vec2::ZERO, 100, 80.0, "egg_sac"); e.ai.sub_state = plouto_rs::sim::enemy::EnemySubState::None; e.ai.sub_timer = 0.15; e.t = 5.0;  s.enemies.push(e); })),
                    ("e boss_brute", Box::new(|s: &mut SimState| { let mut e = plouto_rs::sim::enemy::Enemy::new(77, Vec2::ZERO, 100, 80.0, "boss_brute"); e.ai.sub_state = plouto_rs::sim::enemy::EnemySubState::BruteSeismicWindup; e.ai.sub_timer = 0.15; e.t = 5.0;  s.enemies.push(e); })),
                    ("e boss_thunder", Box::new(|s: &mut SimState| { let mut e = plouto_rs::sim::enemy::Enemy::new(77, Vec2::ZERO, 100, 80.0, "boss_thunder"); e.ai.sub_state = plouto_rs::sim::enemy::EnemySubState::ThunderWindup; e.ai.sub_timer = 0.15; e.t = 5.0;  s.enemies.push(e); })),
                    ("e boss_laser", Box::new(|s: &mut SimState| { let mut e = plouto_rs::sim::enemy::Enemy::new(77, Vec2::ZERO, 100, 80.0, "boss_laser"); e.ai.sub_state = plouto_rs::sim::enemy::EnemySubState::LaserAttack; e.ai.sub_timer = 0.15; e.t = 5.0;  s.enemies.push(e); })),
                    ("e boss_trapmaster", Box::new(|s: &mut SimState| { let mut e = plouto_rs::sim::enemy::Enemy::new(77, Vec2::ZERO, 100, 80.0, "boss_trapmaster"); e.ai.sub_state = plouto_rs::sim::enemy::EnemySubState::None; e.ai.sub_timer = 0.15; e.t = 5.0;  s.enemies.push(e); })),
                    ("e boss_swarmqueen", Box::new(|s: &mut SimState| { let mut e = plouto_rs::sim::enemy::Enemy::new(77, Vec2::ZERO, 100, 80.0, "boss_swarmqueen"); e.ai.sub_state = plouto_rs::sim::enemy::EnemySubState::None; e.ai.sub_timer = 0.15; e.t = 5.0;  s.enemies.push(e); })),
                    ("e boss_abyss_gaze", Box::new(|s: &mut SimState| { let mut e = plouto_rs::sim::enemy::Enemy::new(77, Vec2::ZERO, 100, 80.0, "boss_abyss_gaze"); e.ai.sub_state = plouto_rs::sim::enemy::EnemySubState::AbyssScissorWindup; e.ai.sub_timer = 0.15; e.t = 5.0;  s.enemies.push(e); })),
                    ("e boss_womb_core", Box::new(|s: &mut SimState| { let mut e = plouto_rs::sim::enemy::Enemy::new(77, Vec2::ZERO, 100, 80.0, "boss_womb_core"); e.ai.sub_state = plouto_rs::sim::enemy::EnemySubState::None; e.ai.sub_timer = 0.15; e.t = 5.0;  s.enemies.push(e); })),
                    ("e boss_eclipse_archon", Box::new(|s: &mut SimState| { let mut e = plouto_rs::sim::enemy::Enemy::new(77, Vec2::ZERO, 100, 80.0, "boss_eclipse_archon"); e.ai.sub_state = plouto_rs::sim::enemy::EnemySubState::EclipseTotalityActive; e.ai.sub_timer = 0.15; e.t = 5.0;  s.enemies.push(e); })),
                    ("e boss_eclipse_archon", Box::new(|s: &mut SimState| { let mut e = plouto_rs::sim::enemy::Enemy::new(77, Vec2::ZERO, 100, 80.0, "boss_eclipse_archon"); e.ai.sub_state = plouto_rs::sim::enemy::EnemySubState::EclipseCharge; e.ai.sub_timer = 0.15; e.t = 5.0;  s.enemies.push(e); })),
                    ("pickup ultra", pick("ultra")),
                    ("pickup w-heavy", Box::new(|s: &mut SimState| s.powerups.push(PowerUp::new(Vec2::ZERO, "weapon", Some("heavy".into()))))),
                    ("pickup w-rapid", Box::new(|s: &mut SimState| s.powerups.push(PowerUp::new(Vec2::ZERO, "weapon", Some("rapid".into()))))),
                    ("pickup w-railgun", Box::new(|s: &mut SimState| s.powerups.push(PowerUp::new(Vec2::ZERO, "weapon", Some("railgun".into()))))),
                    ("pickup w-spread", Box::new(|s: &mut SimState| s.powerups.push(PowerUp::new(Vec2::ZERO, "weapon", Some("spread".into()))))),
                    ("pickup w-plasma", Box::new(|s: &mut SimState| s.powerups.push(PowerUp::new(Vec2::ZERO, "weapon", Some("plasma".into()))))),
                    ("pickup w-flak", Box::new(|s: &mut SimState| s.powerups.push(PowerUp::new(Vec2::ZERO, "weapon", Some("flak".into()))))),
                    ("pickup w-mortar", Box::new(|s: &mut SimState| s.powerups.push(PowerUp::new(Vec2::ZERO, "weapon", Some("mortar".into()))))),
                ];
                cols = 6u32;
                for (label, setup) in list.iter().filter(|(l, _)| l.contains(only.as_str())) {
                    let mut sim = fresh();
                    setup(&mut sim);
                    let mut world = WorldRenderer::new();
                    world.reset(&sim);
                    for i in 0..2 {
                        for _ in 0..if i == 0 { 20 } else { 14 } {
                            world.tick_visual_dt(DT);
                            sim.time += DT * 0.15;
                        }
                        cells.push(cell(&mut shot, &sim, &mut world, Vec2::ZERO, label));
                    }
                }
            }
            // Pages of nine rows, magnified 1.5x when viewed.
            for (page, chunk) in cells.chunks((cols * 9) as usize).enumerate() {
                let rows = (chunk.len() as u32).div_ceil(cols);
                let mut out = vec![0u8; (CW * cols * CH * rows * 4) as usize];
                for (i, c) in chunk.iter().enumerate() {
                    let (cx, cy) = (i as u32 % cols, i as u32 / cols);
                    for y in 0..CH {
                        let src = (y * CW * 4) as usize;
                        let dst = (((cy * CH + y) * CW * cols + cx * CW) * 4) as usize;
                        out[dst..dst + (CW * 4) as usize].copy_from_slice(&c[src..src + (CW * 4) as usize]);
                    }
                }
                save(&format!("{dir}/{scene}_{page}.png"), CW * cols, CH * rows, &out);
            }
        }
        "pseq" => {
            const CW: u32 = 320;
            const CH: u32 = 200;
            let (w, h) = (W as f32, H as f32);
            let mut cells: Vec<Vec<u8>> = Vec::new();
            for seq in ["death", "dash", "boost", "shieldhit", "shieldbreak", "hullhit", "focus", "lowhp"] {
                let mut sim = SimState::new(RunSetup { view_w: W, view_h: H, ..RunSetup::default() });
                sim.wave_active = true;
                sim.time = 20.0;
                sim.player.pos = if seq == "dash" { Vec2::new(-5.0, 5.0) } else { Vec2::ZERO };
                sim.player.shield = if seq.starts_with("shield") { 80 } else { 0 };
                let mut world = WorldRenderer::new();
                world.reset(&sim);
                let samples: [usize; 6] = match seq {
                    "death" => [2, 8, 15, 24, 36, 50],
                    "dash" => [3, 6, 9, 13, 17, 22],
                    "boost" => [10, 13, 16, 19, 22, 25],
                    "focus" => [6, 10, 14, 18, 22, 26],
                    "lowhp" => [20, 24, 28, 33, 39, 45],
                    _ => [1, 4, 8, 12, 18, 26],
                };
                let mut f = 0;
                for n in 0..60 {
                    let moving = seq == "dash" && n < 12 || seq == "boost" || seq == "focus";
                    if moving {
                        let speed = if seq == "dash" { 800.0 } else { 260.0 };
                        sim.player.move_vel = Vec2::new(speed, -speed) * 0.7;
                        sim.player.pos = sim.player.pos + sim.player.move_vel * DT;
                    }
                    sim.player.is_dashing = seq == "dash" && n < 12;
                    sim.player.is_boosting = seq == "boost";
                    if seq == "lowhp" { sim.player.max_hp = 100; sim.player.hp = 15; }
                    if seq == "focus" { sim.focus.focus_until = sim.time + 1.0; }
                    if seq == "death" { sim.player.hp = 0; sim.game_over = true; }
                    if n == 0 {
                        match seq {
                            "shieldhit" => {}
                            "hullhit" => sim.player.damage_flash_timer = 0.2,
                            _ => {}
                        }
                    }
                    if n == 1 && seq == "shieldhit" { sim.player.shield = 55; }
                    if n == 1 && seq == "shieldbreak" { sim.player.shield = 0; }
                    sim.player.damage_flash_timer = (sim.player.damage_flash_timer - DT).max(0.0);
                    world.update_camera(&sim, w, h, None, DT);
                    world.tick_visual_dt(DT);
                    sim.time += DT;
                    if seq == "focus" { world.on_step_post(&sim, &[], w, h); }
                    world.cam_world = if seq == "dash" { Vec2::new(70.0, -70.0) } else if moving { sim.player.pos } else { Vec2::ZERO };
                    shot.clear();
                    shot.time = sim.time;
                    let post = world.draw_world(
                        &sim, 1.0, w, h, Vec2::new(1.0, 0.0), None, false, &mut shot.wa, &mut shot.wb,
                        &mut shot.ua, &mut shot.ut, 1.0,
                    );
                    if f < 6 && n == samples[f] {
                        f += 1;
                        shot.ut.clear();
                        shot.ut.draw(seq, FontId::Bold, 13.0, (w - CW as f32) * 0.5 + 6.0, (h + CH as f32) * 0.5 - 8.0,
                            AlignX::Left, AlignY::Center, [235, 240, 255], 255, true);
                        let px = shot.submit(&world, post);
                        let (x0, y0) = ((W - CW) / 2, (H - CH) / 2);
                        let mut out = Vec::with_capacity((CW * CH * 4) as usize);
                        for y in y0..y0 + CH {
                            let a = ((y * W + x0) * 4) as usize;
                            out.extend_from_slice(&px[a..a + (CW * 4) as usize]);
                        }
                        cells.push(out);
                    }
                }
            }
            let rows = (cells.len() as u32).div_ceil(6);
            let mut out = vec![0u8; (CW * 6 * CH * rows * 4) as usize];
            for (i, c) in cells.iter().enumerate() {
                let (cx, cy) = (i as u32 % 6, i as u32 / 6);
                for y in 0..CH {
                    let src = (y * CW * 4) as usize;
                    let dst = (((cy * CH + y) * CW * 6 + cx * CW) * 4) as usize;
                    out[dst..dst + (CW * 4) as usize].copy_from_slice(&c[src..src + (CW * 4) as usize]);
                }
            }
            save(&format!("{dir}/pseq.png"), CW * 6, CH * rows, &out);
        }
        "ui" => ui_scene(&dir, &mut shot, &mut world),
        "perf_fights" => {
            // Whole boss fights, drawn every fourth frame: explosions, hazards and beams included.
            shot.readback = false;
            for kind in ["boss_brute", "boss_thunder", "boss_abyss_gaze", "boss_eclipse_archon"] {
                let mut sim = SimState::new(RunSetup { view_w: W, view_h: H, ..RunSetup::default() });
                sim.wave = 10;
                sim.wave_active = true;
                sim.player.max_hp = 100_000;
                sim.player.hp = 72_000;
                sim.player.damage = 1;
                let mut boss = Enemy::new(sim.alloc_id(), Vec2::new(150.0, 0.0), 8000, 75.0, kind);
                boss.ai.boss_initialized = true;
                boss.ai.boss_max_hp = 30000;
                boss.ai.phase = 2;
                sim.enemies.push(boss);
                world.reset(&sim);
                let mut ms = Vec::new();
                for f in 1..=1200 {
                    tick(&mut sim, &mut world, &mut hud, f);
                    if f % 4 == 0 {
                        let t = std::time::Instant::now();
                        shot.world_frame(&sim, &mut world, &hud);
                        ms.push(t.elapsed().as_secs_f32() * 1000.0);
                    }
                }
                ms.sort_by(f32::total_cmp);
                let at = |q: f32| ms[((ms.len() - 1) as f32 * q) as usize];
                println!("{W}x{H} {kind}: median {:.2} ms, 95% {:.2} ms, worst {:.2} ms", at(0.5), at(0.95), at(1.0));
            }
        }
        "perf" => {
            let mut sim = SimState::new(RunSetup { view_w: W, view_h: H, ..RunSetup::default() });
            sim.wave = 14;
            world.reset(&sim);
            (1..600).for_each(|f| tick(&mut sim, &mut world, &mut hud, f));
            shot.readback = false;
            let t0 = std::time::Instant::now();
            for _ in 0..200 {
                shot.world_frame(&sim, &mut world, &hud);
            }
            let ms = t0.elapsed().as_secs_f32() * 1000.0 / 200.0;
            let t1 = std::time::Instant::now();
            for _ in 0..200 {
                shot.clear();
                world.draw_world(
                    &sim, 1.0, W as f32, H as f32, Vec2::new(1.0, 0.0), None, true, &mut shot.wa,
                    &mut shot.wb, &mut shot.ua, &mut shot.ut, 1.0,
                );
            }
            let cpu = t1.elapsed().as_secs_f32() * 1000.0 / 200.0;
            println!("{W}x{H}: {ms:.2} ms per frame, of which scene build {cpu:.2} ms, {} shapes", shot.wa.instances.len());
        }
        _ => {
            for _ in 0..90 {
                shot.clear();
                world.draw_menu_backdrop(&mut shot.wa, &mut shot.wb, W as f32, H as f32, DT, false);
            }
            let settings = UserSettings::default();
            match scene {
                "menu" => {
                    let mut m = MenuScreen::new();
                    (0..120).for_each(|_| m.update(DT, W, H, false));
                    m.draw(
                        &mut shot.ua, &mut shot.ub, &mut shot.ut, &shot.text.fonts, W, H, 48_250,
                        "normal", "2026-12-22", "ricochet", None, &[], false,
                    );
                }
                "hangar" => {
                    let mut m = HangarScreen::new();
                    m.open_with_progress(Default::default());
                    (0..60).for_each(|_| m.update(DT, W, H, false));
                    m.draw(&mut shot.ua, &mut shot.ub, &mut shot.ut, &shot.text.fonts, W, H);
                }
                "guide" => {
                    let mut m = GuideScreen::new();
                    m.open();
                    (0..60).for_each(|_| m.update(DT, W, H, false));
                    m.draw(
                        &mut shot.ua, &mut shot.ub, &mut shot.ut, &shot.text.fonts, W, H, false,
                    );
                }
                "settings" => {
                    let mut m = SettingsScreen::new(settings, true, true);
                    (0..60).for_each(|_| m.update(DT, W, H));
                    m.draw(&mut shot.ua, &mut shot.ub, &mut shot.ut, W, H);
                }
                "pause" => {
                    let mut m = PauseScreen::new();
                    m.open();
                    (0..60).for_each(|_| m.update(DT, W, H, false));
                    m.draw(&mut shot.ua, &mut shot.ub, &mut shot.ut, &shot.text.fonts, W, H, false);
                }
                "gameover" => {
                    let mut m = GameOverScreen::new();
                    m.score = 31_400;
                    m.wave = 12;
                    m.survived_s = 412.0;
                    m.kills = 188;
                    m.best_combo = 5.5;
                    m.rank = 3;
                    m.near = vec!["Duke of Dash: 80 / 100".into()];
                    (0..240).for_each(|_| m.update(DT, W, H, false, false));
                    m.draw(&mut shot.ua, &mut shot.ub, &mut shot.ut, W, H, false);
                }
                _ => {
                    let mut sim = SimState::new(RunSetup::default());
                    let mut m = BossRewardScreen::new();
                    let offer = plouto_rs::sim::mutations::roll_mutation_offer(
                        &sim.mutations, 2, &mut sim.rng,
                    );
                    if let Some(o) = offer {
                        m.open_mutation_draft(&o, &sim.mutations);
                    }
                    (0..90).for_each(|_| m.update(DT, W, H, false));
                    m.draw(
                        &mut shot.ua, &mut shot.ub, &mut shot.ut, &shot.text.fonts, W, H, false,
                    );
                }
            }
            let post = WorldPostState::default();
            let px = shot.submit(&world, post);
            save(&format!("{dir}/{scene}.png"), W, H, &px);
        }
    }
}

const CELL_W: u32 = 320;
const CELL_H: u32 = 220;

/// The frame's middle, where the camera focus sits.
fn crop(px: &[u8]) -> Vec<u8> {
    let (x0, y0) = ((W - CELL_W) / 2, (H - CELL_H) / 2);
    let mut out = Vec::with_capacity((CELL_W * CELL_H * 4) as usize);
    for y in y0..y0 + CELL_H {
        let a = ((y * W + x0) * 4) as usize;
        out.extend_from_slice(&px[a..a + (CELL_W * 4) as usize]);
    }
    out
}

fn cell_sheet(path: &str, cells: &[Vec<u8>], cols: u32) {
    let rows = (cells.len() as u32).div_ceil(cols);
    let mut out = vec![0u8; (CELL_W * cols * CELL_H * rows * 4) as usize];
    for (i, f) in cells.iter().enumerate() {
        let (cx, cy) = (i as u32 % cols, i as u32 / cols);
        for y in 0..CELL_H {
            let src = (y * CELL_W * 4) as usize;
            let dst = (((cy * CELL_H + y) * CELL_W * cols + cx * CELL_W) * 4) as usize;
            out[dst..dst + (CELL_W * 4) as usize].copy_from_slice(&f[src..src + (CELL_W * 4) as usize]);
        }
    }
    save(path, CELL_W * cols, CELL_H * rows, &out);
}

fn power_sheets(shot: &mut Shot, dir: &str, only: &str) {
    use plouto_rs::render::icons::mutations::draw_mutation_icon;
    use plouto_rs::render::powerup_art::draw_powerup_emblem;
    use plouto_rs::sim::config::powerup_color;
    use plouto_rs::sim::mutations::{CORES, MUTATIONS};

    let want = |name: &str| only.is_empty() || only == name;
    let (w, h) = (W as f32, H as f32);
    if want("icons") {
        let mut list: Vec<(&str, [u8; 3])> = CORES.iter().map(|d| (d.key, d.accent)).collect();
        for key in ["executioner", "slipstream", "cryo_rounds", "stormcaller", "aegis_weave", "scavenger"] {
            let accent = MUTATIONS.iter().find(|d| d.key == key).map_or([255; 3], |d| d.accent);
            list.push((key, accent));
        }
        list.push(("evo_absolute_zero", [190, 240, 255]));
        list.push(("evo_reaper_protocol", [255, 120, 150]));
        shot.clear();
        for (i, (key, col)) in list.iter().enumerate() {
            let x = 20.0 + (i % 5) as f32 * 250.0;
            let top = 700.0 - (i / 5) as f32 * 170.0;
            shot.ua.panel(x, top - 130.0, 236.0, 130.0, 10.0, linear_rgba([14, 22, 38], 255, 1.0));
            for (dx, r) in [(22.0, 8.0), (66.0, 16.0), (158.0, 47.0)] {
                draw_mutation_icon(key, x + dx, top - 58.0, r, *col, 0.0, true, &mut shot.ua, &mut shot.ub);
            }
            shot.ut.draw(*key, FontId::Bold, 12.0, x + 8.0, top - 120.0, AlignX::Left, AlignY::Center, [210, 222, 240], 255, false);
        }
        for (i, key) in ["heal", "shield", "damage", "speed", "firerate", "nova", "aegis", "datacore", "apex", "ultra"].iter().enumerate() {
            let x = 70.0 + i as f32 * 125.0;
            draw_powerup_emblem(key, x, 100.0, 30.0, powerup_color(key), 1.0, 0.0, &mut shot.ua, &mut shot.ub);
            draw_powerup_emblem(key, x, 34.0, 11.0, powerup_color(key), 1.0, 0.0, &mut shot.ua, &mut shot.ub);
        }
        let world = WorldRenderer::new();
        let px = shot.submit(&world, WorldPostState::default());
        save(&format!("{dir}/power_icons.png"), W, H, &px);
    }

    let fresh = || {
        let mut sim = SimState::new(RunSetup { view_w: W, view_h: H, ..RunSetup::default() });
        sim.wave_active = true;
        sim.time = 20.0;
        sim.player.pos = Vec2::new(-1500.0, 0.0);
        sim
    };
    let cell = |shot: &mut Shot, sim: &SimState, world: &mut WorldRenderer, focus: Vec2, label: &str| {
        world.cam_world = focus;
        shot.clear();
        shot.time = sim.time;
        let post = world.draw_world(
            sim, 1.0, w, h, Vec2::new(1.0, 0.0), None, false, &mut shot.wa, &mut shot.wb,
            &mut shot.ua, &mut shot.ut, 1.0,
        );
        shot.ut.draw(
            label, FontId::Bold, 13.0, (w - CELL_W as f32) * 0.5 + 6.0, (h + CELL_H as f32) * 0.5 - 10.0,
            AlignX::Left, AlignY::Center, [235, 240, 255], 255, true,
        );
        // Offscreen chevrons belong to other cells.
        shot.ua.clear();
        crop(&shot.submit(world, post))
    };

    if want("pickups") {
        let mut cells = Vec::new();
        for kind in ["nova", "aegis", "datacore", "apex", "damage", "speed", "firerate", "weapon"] {
            for t in [20.0_f32, 20.45] {
                let mut sim = fresh();
                sim.time = t;
                let weapon = (kind == "weapon").then(|| "railgun".to_string());
                sim.powerups.push(PowerUp::new(Vec2::new(14.0, 14.0), kind, weapon));
                let mut world = WorldRenderer::new();
                world.reset(&sim);
                cells.push(cell(shot, &sim, &mut world, Vec2::ZERO, kind));
            }
        }
        cell_sheet(&format!("{dir}/power_pickups.png"), &cells, 4);
    }

    if want("fx") {
        let mut cells = Vec::new();
        // Chilled enemies beside a warm one.
        for kind in ["chaser", "tank", "swarm", "boss_thunder"] {
            let mut sim = fresh();
            let mut a = Enemy::new(sim.alloc_id(), Vec2::new(-35.0, 35.0), 300, 60.0, kind);
            a.t = 3.0;
            a.chill_until = sim.time + 1.5;
            let mut b = Enemy::new(sim.alloc_id(), Vec2::new(45.0, -45.0), 300, 60.0, kind);
            b.t = 3.0;
            sim.enemies.push(a);
            if kind != "boss_thunder" {
                sim.enemies.push(b);
            }
            let mut world = WorldRenderer::new();
            world.reset(&sim);
            cells.push(cell(shot, &sim, &mut world, Vec2::ZERO, &format!("chilled {kind}")));
        }
        type Setup = fn(&mut SimState);
        let states: [(&str, Setup); 8] = [
            ("ward", |s| s.player.aegis_until = s.time + 3.0),
            ("ward later", |s| {
                s.time += 0.37;
                s.player.aegis_until = s.time + 3.0;
            }),
            ("ward flicker low", |s| s.player.aegis_until = s.time + 0.9),
            ("shield, for contrast", |s| s.player.shield = 60),
            ("damage surge I", |s| {
                s.player.surge_damage.collect(s.time, 12.0);
            }),
            ("fire surge II", |s| {
                for _ in 0..2 {
                    s.player.surge_fire.collect(s.time, 12.0);
                }
            }),
            ("speed surge III", |s| {
                for _ in 0..3 {
                    s.player.surge_speed.collect(s.time, 12.0);
                }
                s.player.move_vel = Vec2::new(200.0, -60.0);
            }),
            ("apex: all III", |s| {
                for _ in 0..3 {
                    s.player.surge_damage.collect(s.time, 12.0);
                    s.player.surge_fire.collect(s.time, 12.0);
                    s.player.surge_speed.collect(s.time, 12.0);
                }
            }),
        ];
        for (label, setup) in states {
            let mut sim = fresh();
            sim.player.pos = Vec2::ZERO;
            setup(&mut sim);
            let mut world = WorldRenderer::new();
            world.reset(&sim);
            cells.push(cell(shot, &sim, &mut world, Vec2::ZERO, label));
        }
        cell_sheet(&format!("{dir}/power_states.png"), &cells, 4);

        let o = Vec2::ZERO;
        let pulse = |color: [u8; 3], radius: f32| {
            vec![
                SimEvent::Shockwave { pos: o, color, max_radius: radius, ttl: 0.4 },
                SimEvent::ArenaPulse { pos: o, radius, color },
            ]
        };
        let strike = vec![
            SimEvent::TetherBeam { from: Vec2::new(-150.0, -150.0), to: o, color: [175, 170, 255] },
            SimEvent::Shockwave { pos: o, color: [175, 170, 255], max_radius: 78.0, ttl: 0.22 },
        ];
        let mut cells = Vec::new();
        for (label, events, times) in [
            ("strike", strike, [0.02_f32, 0.08, 0.18, 0.3]),
            ("absolute zero", pulse([190, 240, 255], 280.0), [0.06, 0.18, 0.4, 0.7]),
            ("nova", pulse([255, 170, 90], 460.0), [0.06, 0.2, 0.45, 0.75]),
        ] {
            for at in times {
                let mut sim = fresh();
                sim.player.pos = if label == "strike" { Vec2::new(-90.0, 30.0) } else { o };
                let mut world = WorldRenderer::new();
                world.reset(&sim);
                world.on_step_post(&sim, &events, w, h);
                let mut left = at;
                while left > 0.0 {
                    let dt = left.min(DT);
                    world.tick_visual_dt(dt);
                    sim.time += dt;
                    left -= dt;
                }
                cells.push(cell(shot, &sim, &mut world, o, &format!("{label} +{at:.2}s")));
            }
        }
        cell_sheet(&format!("{dir}/power_blasts.png"), &cells, 4);
    }
}
