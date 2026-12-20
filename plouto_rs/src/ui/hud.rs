use std::collections::VecDeque;
use std::f32::consts::{FRAC_PI_2, TAU};

use crate::input::touch::{TouchControls, TouchLayout, TouchOwner};
use crate::render::particles::BannerNotice;
use crate::render::sdf::{linear_rgba, mix_rgb, SdfBatch};
use crate::render::text::{AlignX, AlignY, FontId, FontPack, TextBatch};
use crate::sim::config::{ULTRA_BEAM_COLOR, ULTRA_HOLD_SECONDS};
use crate::sim::daily::is_daily_run;
use crate::sim::enemy::{boss_title, BossPersona, EnemySubState};
use crate::sim::mutators::{combined_score_multiplier, format_score_mult, mutator_names};
use crate::sim::powerup::{powerup_duration_seconds, timed_active, timed_powerup_states};
use crate::sim::rpg::{format_perm_hud, format_temp_hud, has_relic, relic_rewards};
use crate::sim::score::{combo_window_fraction, COMBO_DECAY_DELAY};
use crate::sim::state::SimState;
use crate::sim::weapons::get_weapon_color;
use crate::ui::theme::{
    draw_panel, pt_px, ui_scale, UiRect, ACCENT, DANGER, GOLD, MUTED, PANEL, TEXT,
};

/// Simulation time freezes during hitstop, pauses, and reward selection.
fn wave_countdown(state: &SimState) -> Option<(String, f32, [u8; 3])> {
    use crate::sim::config::{BOSS_WAVE_EVERY, WAVE_COOLDOWN};
    if state.wave_active || state.game_over || state.pending_boss_reward.is_some() {
        return None;
    }
    let remaining =
        (WAVE_COOLDOWN - (state.time - state.last_wave_clear)).clamp(0.0, WAVE_COOLDOWN);
    let boss = state.wave % BOSS_WAVE_EVERY == 0;
    let label = if let Some(key) = crate::sim::level::scheduled_boss(state.wave) {
        boss_title(key)
    } else if boss {
        "BOSS INBOUND".to_string()
    } else if state.wave == 1 {
        "GET READY".to_string()
    } else {
        "NEXT WAVE".to_string()
    };
    let seconds = (remaining * 10.0).ceil() / 10.0;
    Some((
        format!("{label}  ·  {seconds:.1}s"),
        remaining / WAVE_COOLDOWN,
        if boss { GOLD } else { ACCENT },
    ))
}

pub const TOAST_SECONDS: f32 = 3.2;
pub const TOAST_FADE_IN_S: f32 = 0.25;
pub const TOAST_FADE_OUT_S: f32 = 0.45;
/// Toasts waiting behind the one on screen. Anything past this is folded into a single
/// "+N more" summary toast, shown after the queue drains, so no unlock goes unannounced.
pub const TOAST_MAX_PENDING: usize = 6;

fn draw_weapon_reload(
    sdf: &mut SdfBatch,
    state: &SimState,
    x: f32,
    y: f32,
    width: f32,
    scale: f32,
) {
    let player = &state.player;
    let interval = (player.next_shot_time - player.last_shot).max(0.001);
    let ready = (1.0 - (player.next_shot_time - state.time).max(0.0) / interval).clamp(0.0, 1.0);
    let color = get_weapon_color(&player.current_weapon.projectile_type);
    sdf.line(
        x,
        y,
        x + width,
        y,
        1.8 * scale,
        linear_rgba([45, 62, 80], 230, 1.0),
    );
    if ready > 0.005 {
        sdf.line(
            x,
            y,
            x + width * ready,
            y,
            1.8 * scale,
            linear_rgba(color, 245, 1.0),
        );
    }
}

fn draw_charge_pips(
    sdf: &mut SdfBatch,
    x: f32,
    y: f32,
    scale: f32,
    charges: i32,
    max: i32,
    color: [u8; 3],
) {
    let count = max.clamp(0, 4);
    for index in 0..count {
        let px = x + (index as f32 - (count - 1) as f32 * 0.5) * 7.0 * scale;
        let radius = 2.1 * scale;
        if index < charges {
            sdf.circle(px, y, radius, linear_rgba(color, 245, 1.0));
        } else {
            sdf.ring(
                px,
                y,
                radius,
                radius,
                0.9 * scale,
                linear_rgba(color, 145, 1.0),
            );
        }
    }
}

/// Cooldown ring fills from empty to ready while the Ultra lockout runs.
pub fn ultra_cooldown_fraction(
    charges: i32,
    cd_left: f32,
    cooldown: f32,
    cooldown_started: bool,
) -> f32 {
    if cd_left > 0.0 {
        if cooldown <= 0.0 {
            0.0
        } else {
            (1.0 - cd_left / cooldown).clamp(0.0, 1.0)
        }
    } else if charges > 0 || cooldown_started {
        1.0
    } else {
        0.0
    }
}

pub fn ultra_ready_alpha(ready: bool, pulse_t: f32, reduce_motion: bool) -> u8 {
    if !ready {
        return if reduce_motion { 190 } else { 175 };
    }
    if reduce_motion {
        return 255;
    }
    (210.0 + 45.0 * (0.5 + 0.5 * (pulse_t * 5.0).sin())).round() as u8
}

#[cfg(test)]
mod ultra_gauge_tests {
    use super::ultra_cooldown_fraction;

    #[test]
    fn countdown_previews_only_scheduled_bosses_and_disappears_at_spawn() {
        use crate::sim::state::{RunSetup, SimState};
        let mut state = SimState::new(RunSetup::default());
        state.wave = 5;
        state.last_wave_clear = 9.0;
        state.time = 10.5;
        let (label, fraction, _) = super::wave_countdown(&state).unwrap();
        assert!(label.contains("STORM SOVEREIGN"));
        assert_eq!(fraction, 0.25);
        state.wave = 45;
        assert!(super::wave_countdown(&state)
            .unwrap()
            .0
            .contains("BOSS INBOUND"));
        state.wave_active = true;
        assert!(super::wave_countdown(&state).is_none());
    }

    #[test]
    fn cooldown_ring_tracks_time_to_use_not_the_charge_count() {
        assert_eq!(ultra_cooldown_fraction(0, 0.0, 10.0, false), 0.0);
        assert!((ultra_cooldown_fraction(1, 5.0, 10.0, true) - 0.5).abs() < 1e-6);
        assert!((ultra_cooldown_fraction(0, 5.0, 10.0, true) - 0.5).abs() < 1e-6);
        assert_eq!(ultra_cooldown_fraction(0, 0.0, 10.0, true), 1.0);
        assert_eq!(ultra_cooldown_fraction(2, 0.0, 10.0, false), 1.0);
        assert_eq!(ultra_cooldown_fraction(1, 5.0, 0.0, true), 0.0);
    }
}

#[cfg(test)]
mod comms_tests {
    use super::AnimatedComms;
    use crate::render::sdf::SdfBatch;
    use crate::render::text::{FontPack, TextBatch};
    use crate::sim::state::{RunSetup, SimState};

    #[test]
    fn type_on_cursor_uses_rendered_geometry_not_a_missing_font_glyph() {
        let state = SimState::new(RunSetup::default());
        let mut comms = AnimatedComms::new();
        comms.update(&state, 0.36);
        let fonts = FontPack::load().expect("HUD fonts should load");

        let mut animated_sdf = SdfBatch::default();
        let mut animated_add = SdfBatch::default();
        let mut animated_text = TextBatch::default();
        comms.draw(
            false,
            1.0,
            1280,
            720,
            &mut animated_sdf,
            &mut animated_add,
            &mut animated_text,
            &fonts,
        );

        assert!(animated_text
            .items
            .iter()
            .all(|item| !item.text.contains('▌')));
        assert!(
            animated_sdf.instances.len() > 3,
            "the animated cursor should add a visible line primitive"
        );

        let mut reduced_sdf = SdfBatch::default();
        let mut reduced_add = SdfBatch::default();
        let mut reduced_text = TextBatch::default();
        comms.draw(
            true,
            1.0,
            1280,
            720,
            &mut reduced_sdf,
            &mut reduced_add,
            &mut reduced_text,
            &fonts,
        );
        assert_eq!(
            animated_sdf.instances.len(),
            reduced_sdf.instances.len() + 1,
            "reduced-motion mode should omit the blinking cursor"
        );
    }

    #[test]
    fn draw_touch_renders_cleanly_on_small_phone_and_tablet() {
        use crate::android_platform::SafeInsets;
        use crate::input::touch::{
            TouchConfig, TouchControls, TouchEvent, TouchHandedness, TouchLayout, TouchPhase,
        };
        use crate::ui::hud::HudState;

        let fonts = FontPack::load().expect("HUD fonts should load");
        let mut state = SimState::new(RunSetup::default());
        state.auto_shoot = false;
        let hud = HudState::new();
        for (w, h, d, hand, opacity) in [
            (1136, 640, 2.0, TouchHandedness::Right, 0.80),
            (1280, 720, 2.0, TouchHandedness::Left, 0.35),
            (2880, 1800, 2.5, TouchHandedness::Right, 1.00),
        ] {
            let layout = TouchLayout::new_with_config_and_insets(
                w,
                h,
                d,
                TouchConfig {
                    handedness: hand,
                    opacity,
                    ..TouchConfig::default()
                },
                SafeInsets::new(40.0 * d * 0.5, 0.0, 0.0, 20.0 * d * 0.5),
            );
            let mut touch = TouchControls::default();
            touch.on_event(
                TouchEvent {
                    id: 1,
                    phase: TouchPhase::Down,
                    pos: layout.move_idle,
                },
                layout,
                true,
            );
            touch.on_event(
                TouchEvent {
                    id: 1,
                    phase: TouchPhase::Move,
                    pos: [
                        layout.move_idle[0] + layout.stick_radius() * 0.5,
                        layout.move_idle[1],
                    ],
                },
                layout,
                true,
            );
            let mut sdf = SdfBatch::default();
            let mut add = SdfBatch::default();
            let mut text = TextBatch::default();
            hud.draw_touch(
                &state, None, layout, &touch, true, &mut sdf, &mut add, &mut text, &fonts,
            );
            assert!(!sdf.instances.is_empty());
            assert!(!text.items.is_empty());
        }
    }
}

#[derive(Debug, Clone)]
pub struct ToastItem {
    pub title: String,
    pub subtitle: String,
}

pub struct ToastQueue {
    pending: VecDeque<ToastItem>,
    /// Toasts folded into the summary because `pending` was full.
    overflow: u32,
    pub current: Option<ToastItem>,
    pub age: f32,
}

impl Default for ToastQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl ToastQueue {
    pub fn new() -> Self {
        Self {
            pending: VecDeque::with_capacity(TOAST_MAX_PENDING),
            overflow: 0,
            current: None,
            age: 0.0,
        }
    }

    /// Queue a toast. Returns true when it is shown or queued on its own, false when it was
    /// folded into the "+N more" summary.
    pub fn push(&mut self, title: impl Into<String>, subtitle: impl Into<String>) -> bool {
        let item = ToastItem {
            title: title.into(),
            subtitle: subtitle.into(),
        };
        if self.current.is_none() {
            self.current = Some(item);
            self.age = 0.0;
            return true;
        }
        if self.pending.len() < TOAST_MAX_PENDING {
            self.pending.push_back(item);
            return true;
        }
        self.overflow = self.overflow.saturating_add(1);
        false
    }

    /// Next toast after the current one: queued items first, then the overflow summary.
    fn next_item(&mut self) -> Option<ToastItem> {
        if let Some(item) = self.pending.pop_front() {
            return Some(item);
        }
        if self.overflow > 0 {
            let n = self.overflow;
            self.overflow = 0;
            return Some(ToastItem {
                title: "More Unlocked".to_string(),
                subtitle: format!("+{n} more, see Hangar"),
            });
        }
        None
    }

    pub fn tick(&mut self, dt: f32) {
        if self.current.is_none() {
            return;
        }
        self.age += dt.max(0.0);
        while self.current.is_some() && self.age >= TOAST_SECONDS {
            self.age -= TOAST_SECONDS;
            self.current = self.next_item();
            if self.current.is_none() {
                self.age = 0.0;
            }
        }
    }

    pub fn alpha(&self, reduce_motion: bool) -> f32 {
        if self.current.is_none() {
            return 0.0;
        }
        if reduce_motion {
            return 1.0;
        }
        if self.age < TOAST_FADE_IN_S {
            (self.age / TOAST_FADE_IN_S).clamp(0.0, 1.0)
        } else {
            let left = TOAST_SECONDS - self.age;
            if left < TOAST_FADE_OUT_S {
                (left / TOAST_FADE_OUT_S).clamp(0.0, 1.0)
            } else {
                1.0
            }
        }
    }

    pub fn clear(&mut self) {
        self.pending.clear();
        self.overflow = 0;
        self.current = None;
        self.age = 0.0;
    }

    /// Toasts still waiting to be shown, including the overflow summary when pending.
    pub fn queued_len(&self) -> usize {
        self.pending.len() + usize::from(self.overflow > 0)
    }
}

const COMMS_MAX_PENDING: usize = 4;
fn run_relic_mask(run_perms: &[String]) -> u32 {
    relic_rewards()
        .enumerate()
        .fold(0, |mask, (index, reward)| {
            mask | (u32::from(has_relic(run_perms, reward.key)) << index)
        })
}

#[derive(Debug, Clone)]
struct CommsLine {
    speaker: &'static str,
    message: String,
    color: [u8; 3],
    duration: f32,
    priority: u8,
    instant: bool,
}

/// Contextual flight chatter with a short, motion-aware type-on animation.
pub struct AnimatedComms {
    current: Option<CommsLine>,
    pending: VecDeque<CommsLine>,
    age: f32,
    last_wave: i32,
    last_boss: Option<(u64, i32)>,
    last_relic_mask: Option<u32>,
    last_hp_fraction: Option<f32>,
    last_buff_mask: Option<u16>,
    ultra_was_ready: Option<bool>,
    last_event: Option<&'static str>,
}

impl Default for AnimatedComms {
    fn default() -> Self {
        Self::new()
    }
}

impl AnimatedComms {
    pub fn new() -> Self {
        Self {
            current: None,
            pending: VecDeque::with_capacity(COMMS_MAX_PENDING),
            age: 0.0,
            last_wave: 0,
            last_boss: None,
            last_relic_mask: None,
            last_hp_fraction: None,
            last_buff_mask: None,
            ultra_was_ready: None,
            last_event: None,
        }
    }

    fn queue(
        &mut self,
        speaker: &'static str,
        message: impl Into<String>,
        color: [u8; 3],
        urgent: bool,
    ) {
        let message = message.into();
        if self
            .current
            .as_ref()
            .is_some_and(|line| line.speaker == speaker && line.message == message)
            || self
                .pending
                .iter()
                .any(|line| line.speaker == speaker && line.message == message)
        {
            return;
        }
        let duration = (message.chars().count() as f32 / 34.0 + 2.4).clamp(3.0, 4.8);
        let priority = match speaker {
            "HULL ALERT" => 4,
            "ARENA CONTROL" => 3,
            "THREAT SCAN" => 2,
            "RELIC CACHE" | "SYSTEMS" => 1,
            _ => 0,
        };
        let line = CommsLine {
            speaker,
            message,
            color,
            duration,
            priority,
            instant: urgent,
        };
        if self.current.is_none() {
            self.current = Some(line);
            self.age = 0.0;
        } else if urgent
            && self
                .current
                .as_ref()
                .is_some_and(|current| priority > current.priority)
        {
            let previous = self
                .current
                .replace(line)
                .expect("checked current comms line");
            if previous.duration - self.age > 0.65 {
                self.enqueue_ordered(previous);
            }
            self.age = 0.0;
        } else if self.pending.len() < COMMS_MAX_PENDING {
            self.enqueue_ordered(line);
        } else {
            self.enqueue_ordered(line);
        }
    }

    fn enqueue_ordered(&mut self, line: CommsLine) {
        if self.pending.len() >= COMMS_MAX_PENDING {
            let lowest = self
                .pending
                .iter()
                .enumerate()
                .min_by_key(|(_, queued)| queued.priority)
                .map(|(idx, queued)| (idx, queued.priority));
            if let Some((idx, rank)) = lowest {
                if rank >= line.priority {
                    return;
                }
                self.pending.remove(idx);
            } else {
                return;
            }
        }
        let insert_at = self
            .pending
            .iter()
            .position(|queued| queued.priority < line.priority)
            .unwrap_or(self.pending.len());
        self.pending.insert(insert_at, line);
    }

    fn advance(&mut self, dt: f32) {
        if self.current.is_none() {
            self.current = self.pending.pop_front();
            self.age = 0.0;
        }
        if self.current.is_none() {
            return;
        }
        self.age += dt.max(0.0);
        while self
            .current
            .as_ref()
            .is_some_and(|line| self.age >= line.duration)
        {
            let duration = self.current.as_ref().map_or(0.0, |line| line.duration);
            self.age -= duration;
            self.current = self.pending.pop_front();
            if self.current.is_none() {
                self.age = 0.0;
            }
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    pub fn update(&mut self, state: &SimState, dt: f32) {
        let hp_fraction = state.player.hp as f32 / state.player.max_hp.max(1) as f32;
        if self.last_wave == 0 && state.wave > 0 {
            self.queue(
                "FLIGHT LINK",
                "We're live. Keep moving and leave yourself a clear lane.",
                ACCENT,
                false,
            );
        } else if state.wave > self.last_wave {
            self.queue(
                "FLIGHT LINK",
                format!(
                    "Wave {}: contacts closing. Keep a lane open and watch their attack tells.",
                    state.wave
                ),
                ACCENT,
                false,
            );
        }
        self.last_wave = state.wave;

        let boss = state
            .enemies
            .iter()
            .find(|enemy| enemy.behavior.starts_with("boss_") && !enemy.is_dead);
        if let Some(boss) = boss {
            if self.last_boss.map(|(id, _)| id) != Some(boss.id) {
                let title = boss_title(&boss.behavior);
                self.queue(
                    "THREAT SCAN",
                    format!("{title} confirmed. {}", boss_comms_intro(&boss.behavior)),
                    [255, 185, 220],
                    true,
                );
            } else if self
                .last_boss
                .is_some_and(|(id, phase)| id == boss.id && boss.ai.phase > phase)
            {
                self.queue(
                    "THREAT SCAN",
                    format!(
                        "Phase {}. {}",
                        boss.ai.phase + 1,
                        boss_comms_phase(&boss.behavior, boss.ai.phase)
                    ),
                    [255, 165, 135],
                    true,
                );
            }
            self.last_boss = Some((boss.id, boss.ai.phase));
        } else {
            self.last_boss = None;
        }

        if let Some(previous) = self.last_hp_fraction {
            if previous > 0.30 && hp_fraction <= 0.30 {
                self.queue(
                    "HULL ALERT",
                    "Critical hull. Break away and use an opening before the next hit lands.",
                    DANGER,
                    true,
                );
            }
        }
        self.last_hp_fraction = Some(hp_fraction);

        let buffs = active_comms_buffs(state);
        if let Some(previous) = self.last_buff_mask {
            let acquired = buffs & !previous;
            if acquired != 0 {
                let bit = acquired.trailing_zeros() as usize;
                let (_, label, advice) = COMMS_BUFFS[bit];
                self.queue(
                    "SYSTEMS",
                    format!("{label} online. {advice}"),
                    crate::sim::config::powerup_color(COMMS_BUFFS[bit].0),
                    false,
                );
            }
        }
        self.last_buff_mask = Some(buffs);

        let relic_mask = run_relic_mask(&state.run_permanent_rewards);
        if let Some(previous) = self.last_relic_mask {
            let acquired = relic_mask & !previous;
            if let Some(reward) = relic_rewards().nth(acquired.trailing_zeros() as usize) {
                let message = format!("{} equipped. {}", reward.title, reward.desc);
                self.queue("RELIC CACHE", message, [115, 220, 250], true);
            }
        }
        self.last_relic_mask = Some(relic_mask);

        let ultra_ready =
            state.player.ultra_charges > 0 && state.player.ultra_cd_until <= state.time;
        if self.ultra_was_ready == Some(false) && ultra_ready {
            self.queue(
                "SYSTEMS",
                "Ultra is charged. Its side gauge is full; unleash it when the pack closes.",
                GOLD,
                false,
            );
        }
        self.ultra_was_ready = Some(ultra_ready);

        let event = state
            .arena_event
            .as_ref()
            .filter(|event| event.active())
            .map(|event| event.kind_name());
        if event.is_some() && event != self.last_event {
            let line = match event.unwrap_or_default() {
                "meteor_shower" => "Meteor shower detected. Move off the marked impact zones.",
                "solar_flare" => "Solar flare incoming. Watch the sweep and cross behind it.",
                "nebula_cloud" => "Nebula cloud ahead. Its field can turn enemy shots aside.",
                _ => "Arena event detected. Keep an eye on the warning markers.",
            };
            self.queue("ARENA CONTROL", line, [255, 205, 125], true);
        }
        self.last_event = event;

        self.advance(dt);
    }

    fn draw(
        &self,
        reduce_motion: bool,
        pulse_t: f32,
        view_w: u32,
        view_h: u32,
        sdf: &mut SdfBatch,
        add: &mut SdfBatch,
        text: &mut TextBatch,
        fonts: &FontPack,
    ) {
        self.draw_positioned(
            reduce_motion,
            pulse_t,
            view_w,
            view_h,
            None,
            sdf,
            add,
            text,
            fonts,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_positioned(
        &self,
        reduce_motion: bool,
        pulse_t: f32,
        view_w: u32,
        view_h: u32,
        touch_override: Option<(f32, f32, f32)>,
        sdf: &mut SdfBatch,
        add: &mut SdfBatch,
        text: &mut TextBatch,
        fonts: &FontPack,
    ) {
        let Some(line) = self.current.as_ref() else {
            return;
        };
        let fade_in = if reduce_motion || line.instant {
            1.0
        } else {
            (self.age / 0.2).clamp(0.0, 1.0)
        };
        let fade_out = if reduce_motion {
            1.0
        } else {
            ((line.duration - self.age) / 0.35).clamp(0.0, 1.0)
        };
        let alpha = fade_in.min(fade_out);
        if alpha <= 0.01 {
            return;
        }

        let s = touch_override
            .map(|(_, _, scale)| scale)
            .unwrap_or_else(|| ui_scale(view_w, view_h));
        let w = view_w as f32;
        let margin = 12.0 * s;
        let max_w = touch_override
            .map(|(_, max_w, _)| max_w)
            .unwrap_or(430.0 * s)
            .max(120.0 * s);
        let panel_w = max_w.min((w - margin * 2.0).max(120.0 * s));
        let message_px = pt_px(9.6, s, 8.0);
        let message_width = (panel_w - 48.0 * s).max(40.0 * s);
        let full_text_mode = reduce_motion || line.instant;
        let wrapped_lines = if full_text_mode {
            fonts.wrap_lines(FontId::Regular, message_px, &line.message, message_width)
        } else {
            Vec::new()
        };
        let panel_h = (46.0 + wrapped_lines.len().saturating_sub(1) as f32 * 12.0) * s;
        let slide = if reduce_motion || line.instant {
            0.0
        } else {
            (1.0 - alpha) * 9.0 * s
        };
        let x = (w - panel_w) * 0.5;
        // Keep chatter below the boss health strip and away from the wave chip,
        // which occupies the lower-center edge of the HUD.
        let y = touch_override
            .map(|(y_base, _, _)| y_base + slide)
            .unwrap_or(margin + 78.0 * s + slide);
        draw_panel(
            sdf,
            UiRect::new(x, y, panel_w, panel_h),
            7.0 * s,
            1.4,
            [8, 20, 32],
            (232.0 * alpha) as u8,
            line.color,
            (185.0 * alpha) as u8,
            2.2 * s,
        );

        let icon_x = x + 17.0 * s;
        let icon_y = y + panel_h * 0.5;
        let speaker_icon = crate::render::icons::IconId::from_comms_speaker(line.speaker);
        crate::render::icons::draw_icon(
            speaker_icon,
            icon_x,
            icon_y,
            9.5 * s,
            line.color,
            alpha,
            pulse_t,
            reduce_motion,
            sdf,
            add,
        );
        let meter_x = x + panel_w - 16.0 * s;
        for i in 0..3 {
            let phase = if reduce_motion {
                0.65
            } else {
                (pulse_t * 8.0 + i as f32 * 1.5).sin().abs()
            };
            let bar_h = (4.0 + phase * 9.0) * s;
            let bx = meter_x - (2 - i) as f32 * 4.2 * s;
            sdf.line(
                bx,
                icon_y - bar_h * 0.5,
                bx,
                icon_y + bar_h * 0.5,
                1.7 * s,
                linear_rgba(line.color, (210.0 * alpha) as u8, 1.0),
            );
        }

        let speaker_px = pt_px(7.4, s, 6.2);
        text.draw(
            line.speaker,
            FontId::Bold,
            speaker_px,
            x + 32.0 * s,
            y + 12.5 * s,
            AlignX::Left,
            AlignY::Center,
            line.color,
            (235.0 * alpha) as u8,
            true,
        );
        let count = line.message.chars().count();
        let visible = if full_text_mode {
            count
        } else {
            ((self.age * 34.0).floor() as usize).min(count)
        };
        if full_text_mode {
            for (index, row) in wrapped_lines.iter().enumerate() {
                text.draw(
                    row,
                    FontId::Regular,
                    message_px,
                    x + 32.0 * s,
                    y + (30.0 + index as f32 * 12.0) * s,
                    AlignX::Left,
                    AlignY::Center,
                    TEXT,
                    (245.0 * alpha) as u8,
                    false,
                );
            }
        } else {
            let shown: String = line.message.chars().take(visible).collect();
            let shown = fonts.fit_text(FontId::Regular, message_px, &shown, message_width);
            let shown_width = fonts.measure(FontId::Regular, message_px, &shown).0;
            text.draw(
                shown,
                FontId::Regular,
                message_px,
                x + 32.0 * s,
                y + 30.0 * s,
                AlignX::Left,
                AlignY::Center,
                TEXT,
                (245.0 * alpha) as u8,
                false,
            );
            if visible < count {
                // Draw the type-on cursor as geometry; the font has no block-cursor
                // glyph, which rendered as a missing-character placeholder.
                let cursor_x = x + 32.0 * s + shown_width + 1.5 * s;
                let cursor_y = y + 30.0 * s;
                let blink = if (pulse_t * 3.0).fract() < 0.52 {
                    1.0
                } else {
                    0.38
                };
                sdf.line(
                    cursor_x,
                    cursor_y - 4.5 * s,
                    cursor_x,
                    cursor_y + 4.5 * s,
                    1.15 * s,
                    linear_rgba(line.color, (220.0 * alpha * blink) as u8, 1.0),
                );
            }
        }
    }
}

const COMMS_BUFFS: [(&str, &str, &str); 11] = [
    (
        "laser",
        "Laser Array",
        "Line up a clear lane to sweep clustered contacts.",
    ),
    (
        "vortex",
        "Vortex Field",
        "Let nearby shots bend wide, then cut through the opening.",
    ),
    (
        "drone",
        "Support Drone",
        "Keep threats in range while it adds steady pressure.",
    ),
    (
        "ricochet",
        "Ricochet Rounds",
        "Angle shots off the arena edge to reach the pack.",
    ),
    (
        "homing",
        "Homing Rounds",
        "Keep moving and let the rounds track dense groups.",
    ),
    (
        "time_slow",
        "Time Dilation",
        "Use the slowed window to cross a crowded lane.",
    ),
    (
        "magnet",
        "Salvage Magnet",
        "Sweep up nearby drops as you pass; keep moving under fire.",
    ),
    (
        "boost",
        "Boost Overdrive",
        "Save a burst to slip through a closing gap.",
    ),
    (
        "weapon",
        "Weapon Surge",
        "Press the attack while the damage surge is active.",
    ),
    (
        "repulsor",
        "Repulsor",
        "Save its pulse to clear a close threat.",
    ),
    (
        "chain",
        "Chain Surge",
        "Aim into a cluster and let the arcs jump between targets.",
    ),
];

fn boss_comms_intro(behavior: &str) -> &'static str {
    match behavior {
        "boss_thunder" => {
            "Track its multi-blink tripwires, then cross the converging thunder lanes cleanly."
        }
        "boss_laser" => {
            "Cross the opposed beam sweep and shatter refraction crystals before they split into tri-beams."
        }
        "boss_trapmaster" => {
            "Break out of the horseshoe spike funnel early and avoid lingering molten slag pools."
        }
        "boss_swarmqueen" => {
            "Intercept flank artillery eggs before they hatch; watch for her swarm rally and wing-swoop."
        }
        "boss_brute" => {
            "Sidestep its chained bull-rushes, and clear its seismic ground fissures if you circle close."
        }
        "boss_abyss_gaze" => {
            "Its violet cage traps movement, NOT your shots—fire right through while weaving past Void Meteors."
        }
        "boss_womb_core" => {
            "Strafe steadily as its hovering spear phalanx locks on in sequence, then clear the embedded stakes."
        }
        "boss_eclipse_archon" => {
            "Stay inside the rotating cyan corona arc during Totality and dodge returning boomerang lances."
        }
        _ => "Read the windup, then move through an open lane.",
    }
}

fn boss_comms_phase(behavior: &str, phase: i32) -> &'static str {
    match (behavior, phase) {
        ("boss_thunder", 2..) => {
            "Triple-blink tripwires and a center spiral storm surge join the cycle; keep moving."
        }
        ("boss_thunder", 1..) => {
            "Three-blink tripwire trails and a tighter thunder cross-cage raise the tempo."
        }
        ("boss_laser", 1..) => {
            "Opposed scissor sweeps and refraction crystal nodes lock down the floor; break the prisms."
        }
        ("boss_trapmaster", 1..) => {
            "Molten slag pools and telegraphed Engineer call-ins join the spike funnels."
        }
        ("boss_swarmqueen", 1..) => {
            "Predator wing-swoops drop spore pods across your retreat; clear flank eggs fast."
        }
        ("boss_brute", 2..) => {
            "Triple ricochet charges, molten boulders, and seismic fissures punish standing still."
        }
        ("boss_brute", 1..) => {
            "Double bull-rushes and molten boulders arrive; punish its stun after wall impact."
        }
        ("boss_abyss_gaze", 1..) => {
            "The containment cage tightens with spiral Void Meteors and twin iris scissor beams."
        }
        ("boss_womb_core", 1..) => {
            "More floating gimbal spears and chain-detonating pulse stakes join the phalanx cascade."
        }
        ("boss_eclipse_archon", 1..) => {
            "Totality gravity strengthens and boomerang lances converge on its drifting wake."
        }
        _ => "The pattern is changing; follow the new floor and beam tells.",
    }
}

fn active_comms_buffs(state: &SimState) -> u16 {
    let mut mask = 0u16;
    for (i, (kind, _, _)) in COMMS_BUFFS[..9].iter().enumerate() {
        let active = match *kind {
            "laser" => timed_active(state.player.laser_until, state.time),
            "vortex" => timed_active(state.player.vortex_until, state.time),
            "drone" => timed_active(state.player.drone_until, state.time),
            "ricochet" => timed_active(state.player.ricochet_until, state.time),
            "homing" => timed_active(state.player.homing_until, state.time),
            "time_slow" => timed_active(state.player.time_slow_until, state.time),
            "magnet" => timed_active(state.player.magnet_until, state.time),
            "boost" => timed_active(state.player.infinite_boost_until, state.time),
            "weapon" => timed_active(state.player.weapon_until, state.time),
            _ => false,
        };
        if active {
            mask |= 1 << i;
        }
    }
    if state.repulsor.charges > 0 || state.time < state.repulsor.cooldown_until {
        mask |= 1 << 9;
    }
    if state.chain.is_active(state.time) {
        mask |= 1 << 10;
    }
    mask
}

#[derive(Default)]
pub struct ComboRingAnim {
    pub frac: f32,
    pub pulse: f32,
    last_combo: f32,
    last_time: f32,
}

impl ComboRingAnim {
    pub fn update(
        &mut self,
        combo: f32,
        combo_timer: f32,
        sim_time: f32,
        dt: f32,
        reduce_motion: bool,
    ) {
        self.update_with_window(
            combo,
            combo_timer,
            sim_time,
            dt,
            reduce_motion,
            COMBO_DECAY_DELAY,
        );
    }

    fn update_with_window(
        &mut self,
        combo: f32,
        combo_timer: f32,
        sim_time: f32,
        dt: f32,
        reduce_motion: bool,
        window: f32,
    ) {
        if combo <= 1.001 {
            self.frac = 0.0;
            self.last_combo = combo;
        } else {
            if combo > self.last_combo + 0.01 && !reduce_motion {
                self.pulse = 1.0;
            }
            self.last_combo = combo;
            let elapsed = (sim_time - combo_timer).max(0.0);
            self.frac = combo_window_fraction(elapsed, window);
        }
        if reduce_motion {
            self.pulse = 0.0;
        } else {
            self.pulse = (self.pulse - dt * 3.8).max(0.0);
        }
        self.last_time = sim_time;
    }
}

pub struct HudState {
    pub hp_anim: f32,
    pub shield_anim: f32,
    pub boost_anim: f32,
    pub boss_lag_hp: f32,
    pub last_boss_id: Option<u64>,
    pub boss_phase: i32,
    pub boss_phase_flash: f32,
    pub hp_hit_flash: f32,
    pub combo_ring: ComboRingAnim,
    pub toasts: ToastQueue,
    pub comms: AnimatedComms,
    relic_flash: [f32; u32::BITS as usize],
    last_relic_mask: Option<u32>,
    last_player_hp: Option<i32>,
    pulse_t: f32,
}

impl Default for HudState {
    fn default() -> Self {
        Self::new()
    }
}

impl HudState {
    pub fn new() -> Self {
        Self {
            hp_anim: 1.0,
            shield_anim: 0.0,
            boost_anim: 1.0,
            boss_lag_hp: 1.0,
            last_boss_id: None,
            boss_phase: 0,
            boss_phase_flash: 0.0,
            hp_hit_flash: 0.0,
            combo_ring: ComboRingAnim::default(),
            toasts: ToastQueue::new(),
            comms: AnimatedComms::new(),
            relic_flash: [0.0; u32::BITS as usize],
            last_relic_mask: None,
            last_player_hp: None,
            pulse_t: 0.0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_active_buff_badges(
        &self,
        state: &SimState,
        start_x: f32,
        start_y: f32,
        s: f32,
        sdf: &mut SdfBatch,
        add: &mut SdfBatch,
        text: &mut TextBatch,
    ) -> usize {
        let mut items: Vec<(&'static str, String, f32, bool)> = Vec::new();
        for status in timed_powerup_states(&state.player) {
            if timed_active(status.until, state.time) {
                let remaining = (status.until - state.time).max(0.0);
                let rem = remaining.ceil().max(1.0) as i32;
                items.push((
                    status.kind,
                    format!("{rem}s"),
                    remaining / status.duration.max(0.1),
                    remaining <= 3.0,
                ));
            }
        }
        if state.repulsor.charges > 0 || state.time < state.repulsor.cooldown_until {
            let txt = if state.repulsor.charges > 0 {
                format!("x{}", state.repulsor.charges)
            } else {
                let cd = (state.repulsor.cooldown_until - state.time).ceil().max(1.0) as i32;
                format!("{cd}s")
            };
            let cooldown = crate::sim::config::REPULSOR_COOLDOWN_SECONDS.max(0.1);
            let cd_left = (state.repulsor.cooldown_until - state.time).max(0.0);
            let progress = if cd_left > 0.0 {
                (1.0 - cd_left / cooldown).clamp(0.0, 1.0)
            } else if state.repulsor.charges > 0 {
                1.0
            } else {
                0.0
            };
            let urgent = cd_left > 0.0 && cd_left <= 3.0;
            items.push(("repulsor", txt, progress, urgent));
        }
        if state.chain.is_active(state.time) {
            let remaining = (state.chain.until - state.time).max(0.0);
            let rem = remaining.ceil().max(1.0) as i32;
            items.push((
                "chain",
                format!("{rem}s"),
                remaining
                    / powerup_duration_seconds("chain", None)
                        .unwrap_or(1.0)
                        .max(0.1),
                remaining <= 3.0,
            ));
        }

        let badge_w = 56.0 * s;
        let badge_h = 24.0 * s;
        let gap = 6.0 * s;
        let rows = (items.len() + 3) / 4;
        for (idx, (kind, label, progress, urgent)) in items.into_iter().enumerate() {
            let col_idx = idx % 4;
            let row_idx = idx / 4;
            let bx = start_x + col_idx as f32 * (badge_w + gap);
            let row_offset = row_idx as f32 * (badge_h + gap);
            let by = if cfg!(target_os = "android") {
                start_y - row_offset
            } else {
                start_y + row_offset
            };
            let col = crate::sim::config::powerup_color(kind);
            let rect = UiRect::new(bx, by, badge_w, badge_h);
            draw_panel(sdf, rect, 5.0 * s, 1.2, [12, 20, 34], 222, col, 175, 0.0);
            let icon_x = bx + 12.5 * s;
            let icon_y = by + badge_h * 0.5;
            let ring_r = 9.3 * s;
            sdf.ring(
                icon_x,
                icon_y,
                ring_r,
                ring_r,
                1.0 * s,
                linear_rgba([30, 42, 58], 230, 1.0),
            );
            if progress > 0.002 {
                let warning = urgent && !state.runtime.reduce_motion;
                let warning_mix = if warning {
                    0.45 + 0.25 * (self.pulse_t * 7.0 + idx as f32).sin().abs()
                } else {
                    0.0
                };
                let ring_col = mix_rgb(col, GOLD, warning_mix);
                sdf.arc(
                    icon_x,
                    icon_y,
                    ring_r,
                    1.6 * s,
                    FRAC_PI_2 - progress.clamp(0.0, 1.0) * TAU,
                    progress.clamp(0.0, 1.0) * TAU,
                    linear_rgba(ring_col, 248, 1.0),
                );
                if warning {
                    add.ellipse_glow(
                        icon_x,
                        icon_y,
                        ring_r * 1.35,
                        ring_r * 1.35,
                        2.2,
                        linear_rgba(col, 42, 1.3),
                    );
                }
            }
            crate::render::powerup_art::draw_powerup_emblem(
                kind,
                icon_x,
                icon_y,
                7.6 * s,
                col,
                1.0,
                self.pulse_t,
                sdf,
                add,
            );
            if !state.runtime.reduce_motion && progress > 0.12 {
                let sparkle_t = self.pulse_t * 1.7 + idx as f32 * 1.91;
                let sparkle_x = icon_x + sparkle_t.cos() * ring_r;
                let sparkle_y = icon_y + sparkle_t.sin() * ring_r;
                sdf.circle(
                    sparkle_x,
                    sparkle_y,
                    1.0 * s,
                    linear_rgba([235, 250, 255], 230, 1.0),
                );
                add.glow(
                    sparkle_x,
                    sparkle_y,
                    3.2 * s,
                    2.2,
                    linear_rgba(col, 95, 1.35),
                );
            }
            text.draw(
                label,
                FontId::Bold,
                pt_px(10.0, s, 8.5),
                bx + 25.0 * s,
                by + badge_h * 0.5,
                AlignX::Left,
                AlignY::Center,
                TEXT,
                245,
                true,
            );
        }
        rows
    }

    fn draw_run_relic_badges(
        &self,
        state: &SimState,
        start_x: f32,
        start_y: f32,
        s: f32,
        sdf: &mut SdfBatch,
        add: &mut SdfBatch,
        text: &mut TextBatch,
        fonts: &FontPack,
    ) {
        let badge_w = 122.0 * s;
        let badge_h = 32.0 * s;
        let gap = 7.0 * s;
        let catalog: Vec<_> = relic_rewards().collect();
        let owned: Vec<_> = state
            .run_permanent_rewards
            .iter()
            .filter_map(|key| catalog.iter().position(|reward| reward.key == key))
            .collect();
        let visible = if owned.len() > 4 { 3 } else { owned.len() };
        for (shown, &idx) in owned[owned.len() - visible..].iter().enumerate() {
            let reward = catalog[idx];
            let pulse = if state.runtime.reduce_motion {
                0.0
            } else {
                (self.pulse_t * 2.1 + idx as f32 * 1.7).sin() * 0.5 + 0.5
            };
            let flash = self.relic_flash[idx].clamp(0.0, 1.0);
            let edge_alpha = (145.0 + pulse * 45.0 + flash * 65.0).clamp(0.0, 255.0) as u8;
            let col = mix_rgb(
                [193, 146, 255],
                [255, 255, 255],
                (flash * 0.58 + pulse * 0.10).clamp(0.0, 0.7),
            );
            let bx = start_x + shown as f32 * (badge_w + gap);
            let rect = UiRect::new(bx, start_y, badge_w, badge_h);
            draw_panel(
                sdf,
                rect,
                6.0 * s,
                1.35,
                [12, 18, 31],
                225,
                col,
                edge_alpha,
                1.0 * s,
            );

            let icon_x = bx + 17.0 * s;
            let icon_y = start_y + badge_h * 0.5;
            if let Some(relic_icon) = crate::render::icons::IconId::from_reward_key(reward.key) {
                crate::render::icons::draw_icon(
                    relic_icon,
                    icon_x,
                    icon_y,
                    8.5 * s,
                    col,
                    1.0,
                    self.pulse_t + idx as f32 * 0.7,
                    state.runtime.reduce_motion,
                    sdf,
                    add,
                );
                if flash > 0.0 && !state.runtime.reduce_motion {
                    add.glow(
                        icon_x,
                        icon_y,
                        (10.0 + flash * 7.0) * s,
                        2.0,
                        linear_rgba(col, (70.0 + flash * 110.0) as u8, 1.3),
                    );
                }
            }

            let title_px = pt_px(8.8, s, 7.5);
            let title = fonts.fit_text(FontId::Bold, title_px, reward.title, 91.0 * s);
            text.draw(
                title,
                FontId::Bold,
                title_px,
                bx + 31.0 * s,
                icon_y,
                AlignX::Left,
                AlignY::Center,
                TEXT,
                250,
                true,
            );
        }
        if owned.len() > visible {
            text.draw(
                format!("+{} relics", owned.len() - visible),
                FontId::Bold,
                pt_px(8.8, s, 7.5),
                start_x + visible as f32 * (badge_w + gap),
                start_y + badge_h * 0.5,
                AlignX::Left,
                AlignY::Center,
                [193, 146, 255],
                230,
                false,
            );
        }
    }

    pub fn reset(&mut self) {
        self.hp_anim = 1.0;
        self.shield_anim = 0.0;
        self.boost_anim = 1.0;
        self.boss_lag_hp = 1.0;
        self.last_boss_id = None;
        self.boss_phase = 0;
        self.boss_phase_flash = 0.0;
        self.hp_hit_flash = 0.0;
        self.combo_ring = ComboRingAnim::default();
        self.toasts.clear();
        self.comms.reset();
        self.relic_flash.fill(0.0);
        self.last_relic_mask = None;
        self.last_player_hp = None;
        self.pulse_t = 0.0;
    }

    pub fn update(&mut self, state: &SimState, dt: f32) {
        let dt = dt.max(0.0);
        let rm = state.runtime.reduce_motion;
        if rm {
            self.pulse_t = 0.0;
        } else {
            self.pulse_t += dt;
        }
        self.toasts.tick(dt);
        self.comms.update(state, dt);

        let relic_mask = run_relic_mask(&state.run_permanent_rewards);
        for flash in &mut self.relic_flash {
            if rm {
                *flash = 0.0;
            } else {
                *flash = (*flash - dt * 1.8).max(0.0);
            }
        }
        if let Some(previous_mask) = self.last_relic_mask {
            if !rm {
                for idx in 0..self.relic_flash.len() {
                    let bit = 1 << idx;
                    if relic_mask & bit != 0 && previous_mask & bit == 0 {
                        self.relic_flash[idx] = 1.0;
                    }
                }
            }
        }
        self.last_relic_mask = Some(relic_mask);

        if let Some(last_hp) = self.last_player_hp {
            if state.player.hp < last_hp && !rm {
                self.hp_hit_flash = 1.0;
            }
        }
        self.last_player_hp = Some(state.player.hp);
        self.hp_hit_flash = if rm {
            0.0
        } else {
            (self.hp_hit_flash - dt * 3.5).max(0.0)
        };

        let hp_target =
            (state.player.hp as f32 / state.player.max_hp.max(1) as f32).clamp(0.0, 1.0);
        let sh_target =
            (state.player.shield as f32 / crate::sim::config::SHIELD_MAX as f32).clamp(0.0, 1.0);
        let bs_target =
            (state.player.boost_energy / state.player.boost_max_energy.max(1.0)).clamp(0.0, 1.0);

        let k = if rm { 1.0 } else { (dt * 14.0).clamp(0.0, 1.0) };
        self.hp_anim += (hp_target - self.hp_anim) * k;
        self.shield_anim += (sh_target - self.shield_anim) * k;
        self.boost_anim += (bs_target - self.boost_anim) * k;

        self.combo_ring.update_with_window(
            state.score.combo,
            state.score.combo_timer,
            state.time,
            dt,
            rm,
            COMBO_DECAY_DELAY + state.temp_mods.combo_grace,
        );

        // Track boss HP lag bar
        if let Some(boss) = state
            .enemies
            .iter()
            .find(|e| e.behavior.starts_with("boss_") && !e.is_dead)
        {
            let max_hp = boss.ai.boss_max_hp.max(boss.max_hp).max(1) as f32;
            let cur_frac = (boss.hp as f32 / max_hp).clamp(0.0, 1.0);
            if self.last_boss_id != Some(boss.id) {
                self.last_boss_id = Some(boss.id);
                self.boss_lag_hp = cur_frac;
                self.boss_phase = boss.ai.phase.clamp(0, 2);
                self.boss_phase_flash = 0.0;
            } else if rm {
                self.boss_lag_hp = cur_frac;
            } else if self.boss_lag_hp > cur_frac {
                self.boss_lag_hp = (self.boss_lag_hp - dt * 0.35).max(cur_frac);
            } else {
                self.boss_lag_hp = cur_frac;
            }
            let phase = boss.ai.phase.clamp(0, 2);
            if phase > self.boss_phase && !rm {
                self.boss_phase_flash = 1.0;
            }
            self.boss_phase = phase;
        } else {
            self.last_boss_id = None;
            self.boss_phase = 0;
            self.boss_phase_flash = 0.0;
        }
        self.boss_phase_flash = (self.boss_phase_flash - dt * 1.2).max(0.0);
    }

    /// Compact phone HUD paired with the Android touch layout. All cooldowns
    /// and status values are read from the same simulation fields as desktop.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_touch(
        &self,
        state: &SimState,
        banner: Option<&BannerNotice>,
        layout: TouchLayout,
        touch: &TouchControls,
        interactive: bool,
        sdf: &mut SdfBatch,
        add: &mut SdfBatch,
        text: &mut TextBatch,
        fonts: &FontPack,
    ) {
        let w = layout.width;
        let h = layout.height;
        let d = layout.density;
        let hs = layout.hud_scale;
        let safe_left = layout.safe_left;
        let safe_right = layout.safe_right;
        let safe_x = layout.safe_x;
        let safe_y = layout.safe_top;
        let rm = state.runtime.reduce_motion;
        let top = h - safe_y;
        let panel_h = 50.0 * hs;
        let panel = UiRect::new(safe_left, top - panel_h, 190.0 * hs, panel_h);
        draw_panel(sdf, panel, 7.0 * hs, 1.3, PANEL, 218, ACCENT, 118, 1.4 * hs);

        let text_px = |sp: f32| (sp * hs).max(7.2 * d) * (96.0 / 72.0);
        let bar_x = panel.x + 44.0 * hs;
        let bar_w = 92.0 * hs;
        let value_x = panel.x + panel.w - 8.0 * hs;
        let draw_bar = |sdf: &mut SdfBatch,
                        add: &mut SdfBatch,
                        text: &mut TextBatch,
                        y: f32,
                        icon: crate::render::icons::IconId,
                        value: String,
                        frac: f32,
                        color: [u8; 3]| {
            crate::render::icons::draw_icon(
                icon,
                panel.x + 21.0 * hs,
                y + 4.5 * hs,
                8.5 * hs,
                color,
                0.96,
                self.pulse_t,
                rm,
                sdf,
                add,
            );
            sdf.panel(
                bar_x,
                y + 0.5 * hs,
                bar_w,
                8.0 * hs,
                3.0 * hs,
                linear_rgba([31, 42, 57], 245, 1.0),
            );
            if frac > 0.002 {
                sdf.panel(
                    bar_x,
                    y + 0.5 * hs,
                    (bar_w * frac.clamp(0.0, 1.0)).max(3.0 * hs),
                    8.0 * hs,
                    3.0 * hs,
                    linear_rgba(color, 250, 1.0),
                );
            }
            text.draw(
                value,
                FontId::Bold,
                text_px(9.2),
                value_x,
                y + 4.5 * hs,
                AlignX::Right,
                AlignY::Center,
                TEXT,
                255,
                true,
            );
        };
        draw_bar(
            sdf,
            add,
            text,
            panel.y + 30.0 * hs,
            crate::render::icons::IconId::HudHull,
            format!("{}/{}", state.player.hp.max(0), state.player.max_hp),
            self.hp_anim,
            if self.hp_anim < 0.3 {
                DANGER
            } else if self.hp_anim < 0.55 {
                [235, 190, 75]
            } else {
                [110, 215, 125]
            },
        );
        draw_bar(
            sdf,
            add,
            text,
            panel.y + 11.0 * hs,
            crate::render::icons::IconId::HudShield,
            state.player.shield.to_string(),
            self.shield_anim,
            [84, 176, 232],
        );

        let pause = UiRect::new(
            layout.pause_button.x,
            layout.pause_button.y,
            layout.pause_button.w,
            layout.pause_button.h,
        );
        let right_reserved = pause.w
            + 8.0 * hs
            + if state.score.combo > 1.001 {
                68.0 * hs
            } else {
                0.0
            };
        let hud_x = panel.x + panel.w + 10.0 * hs;
        let score_room = (w - safe_right - hud_x - right_reserved).max(48.0 * hs);
        crate::render::icons::draw_icon(
            crate::render::icons::IconId::HudWave,
            hud_x + 8.0 * hs,
            top - 14.0 * hs,
            8.0 * hs,
            ACCENT,
            0.96,
            self.pulse_t,
            rm,
            sdf,
            add,
        );
        text.draw(
            if let Some((label, _, _)) = wave_countdown(state) {
                fonts.fit_text(
                    FontId::Head,
                    text_px(12.0),
                    &format!("{:02}  {label}", state.wave),
                    (score_room - 22.0 * hs).max(36.0 * hs),
                )
            } else {
                format!("{:02}", state.wave)
            },
            FontId::Head,
            text_px(12.0),
            hud_x + 21.0 * hs,
            top - 14.0 * hs,
            AlignX::Left,
            AlignY::Center,
            ACCENT,
            255,
            true,
        );
        crate::render::icons::draw_icon(
            crate::render::icons::IconId::HudScore,
            hud_x + 8.0 * hs,
            top - 34.0 * hs,
            8.0 * hs,
            GOLD,
            0.96,
            self.pulse_t,
            rm,
            sdf,
            add,
        );
        text.draw(
            fonts.fit_text(
                FontId::Head,
                text_px(12.0),
                &format_score_commas(state.score.score),
                (score_room - 22.0 * hs).max(36.0 * hs),
            ),
            FontId::Head,
            text_px(12.0),
            hud_x + 21.0 * hs,
            top - 34.0 * hs,
            AlignX::Left,
            AlignY::Center,
            TEXT,
            250,
            true,
        );

        // Compact XP progress bar + level badge directly under top-left Hull/Shield panel
        let xp_frac = (state.xp as f32 / state.xp_next.max(1) as f32).clamp(0.0, 1.0);
        let xp_bar = UiRect::new(panel.x, panel.y - 14.0 * hs, panel.w, 10.0 * hs);
        sdf.panel(
            xp_bar.x,
            xp_bar.y,
            xp_bar.w,
            xp_bar.h,
            3.0 * hs,
            linear_rgba([16, 24, 38], 215, 1.0),
        );
        if xp_frac > 0.01 {
            sdf.panel(
                xp_bar.x + 1.0 * hs,
                xp_bar.y + 1.0 * hs,
                ((xp_bar.w - 2.0 * hs) * xp_frac).max(2.0 * hs),
                xp_bar.h - 2.0 * hs,
                2.5 * hs,
                linear_rgba([110, 242, 212], 235, 1.0),
            );
        }
        text.draw(
            format!("LV {} · {}%", state.level, (xp_frac * 100.0) as i32),
            FontId::Bold,
            text_px(7.0),
            xp_bar.x + xp_bar.w * 0.5,
            xp_bar.y + xp_bar.h * 0.5,
            AlignX::Center,
            AlignY::Center,
            [240, 252, 255],
            245,
            true,
        );
        let tier = state.score.overdrive_tier();
        if tier != crate::sim::score::OverdriveTier::None {
            text.draw(
                format!("{} {:.1}x", tier.label(), state.score.combo),
                FontId::Bold,
                text_px(8.0),
                xp_bar.x,
                xp_bar.y - 9.0 * hs,
                AlignX::Left,
                AlignY::Center,
                tier.color(),
                250,
                true,
            );
        }
        if let Some(obj) = &state.objective {
            let ot = format!("{} {:.0}s", obj.label(), obj.time_left());
            text.draw(
                ot,
                FontId::Bold,
                text_px(8.0),
                w * 0.5,
                top - 48.0 * hs,
                AlignX::Center,
                AlignY::Center,
                [255, 224, 110],
                245,
                true,
            );
        }

        let auto_rect = UiRect::new(
            layout.auto_fire_button.x,
            layout.auto_fire_button.y,
            layout.auto_fire_button.w,
            layout.auto_fire_button.h,
        );
        let auto_col = if state.auto_shoot {
            [84, 205, 159]
        } else {
            [114, 129, 148]
        };
        draw_panel(
            sdf,
            auto_rect,
            7.0 * hs,
            1.3,
            [14, 26, 39],
            220,
            auto_col,
            195,
            0.0,
        );
        crate::render::icons::draw_icon(
            if state.auto_shoot {
                crate::render::icons::IconId::HudAutoOn
            } else {
                crate::render::icons::IconId::HudAutoOff
            },
            auto_rect.x + 13.0 * hs,
            auto_rect.y + auto_rect.h * 0.5,
            7.8 * hs,
            auto_col,
            1.0,
            self.pulse_t,
            rm,
            sdf,
            add,
        );
        text.draw(
            if state.auto_shoot { "AUTO" } else { "MANUAL" },
            FontId::Bold,
            text_px(9.2),
            auto_rect.x + 25.0 * hs,
            auto_rect.y + auto_rect.h * 0.5,
            AlignX::Left,
            AlignY::Center,
            TEXT,
            255,
            false,
        );

        let weapon = state.player.current_weapon.name.to_ascii_uppercase();
        let weapon_color = get_weapon_color(&state.player.current_weapon.projectile_type);
        let weapon_x = auto_rect.x + auto_rect.w + 9.0 * hs;
        let weapon_room = (w - safe_right - weapon_x - pause.w - 16.0 * hs)
            .min(176.0 * hs)
            .max(1.0);
        let weapon_label = if timed_active(state.player.weapon_until, state.time) {
            format!(
                "{} · {}s",
                weapon,
                (state.player.weapon_until - state.time).ceil() as i32
            )
        } else {
            weapon
        };
        crate::render::icons::draw_icon(
            crate::render::icons::IconId::from_weapon(&state.player.current_weapon.key),
            weapon_x + 9.0 * hs,
            auto_rect.y + auto_rect.h * 0.58,
            9.2 * hs,
            weapon_color,
            1.0,
            self.pulse_t,
            rm,
            sdf,
            add,
        );
        text.draw(
            fonts.fit_text(
                FontId::Bold,
                text_px(10.0),
                &weapon_label,
                (weapon_room - 22.0 * hs).max(30.0 * hs),
            ),
            FontId::Bold,
            text_px(10.0),
            weapon_x + 22.0 * hs,
            auto_rect.y + auto_rect.h * 0.58,
            AlignX::Left,
            AlignY::Center,
            weapon_color,
            250,
            true,
        );
        draw_weapon_reload(
            sdf,
            state,
            weapon_x,
            auto_rect.y + 4.5 * hs,
            weapon_room,
            hs,
        );

        draw_panel(
            sdf,
            pause,
            8.0 * hs,
            1.3,
            [12, 22, 35],
            228,
            ACCENT,
            180,
            0.0,
        );
        let bar_h = pause.h * 0.42;
        let bar_w_p = (pause.w * 0.095).max(2.6 * d);
        let bar_y = pause.y + (pause.h - bar_h) * 0.5;
        let bar_gap = pause.w * 0.14;
        sdf.panel(
            pause.x + pause.w * 0.5 - bar_gap * 0.5 - bar_w_p,
            bar_y,
            bar_w_p,
            bar_h,
            1.0 * hs,
            linear_rgba(TEXT, 255, 1.0),
        );
        sdf.panel(
            pause.x + pause.w * 0.5 + bar_gap * 0.5,
            bar_y,
            bar_w_p,
            bar_h,
            1.0 * hs,
            linear_rgba(TEXT, 255, 1.0),
        );

        if state.score.combo > 1.001 {
            let combo_w = 58.0 * hs;
            let combo_h = (pause.h * 0.80).max(26.0 * d);
            let combo_x = pause.x - combo_w - 8.0 * hs;
            let combo_y = pause.y + (pause.h - combo_h) * 0.5;
            draw_panel(
                sdf,
                UiRect::new(combo_x, combo_y, combo_w, combo_h),
                7.0 * hs,
                1.2,
                [15, 24, 37],
                210,
                GOLD,
                135,
                0.0,
            );
            text.draw(
                format!("x{:.1}", state.score.combo),
                FontId::Bold,
                text_px(13.5),
                combo_x + combo_w * 0.5,
                combo_y + combo_h * 0.5,
                AlignX::Center,
                AlignY::Center,
                GOLD,
                255,
                true,
            );
        }

        // Boss status sits neatly beneath the compact top rows so small screens keep
        // the center arena and thumb controls completely clear.
        let boss = state
            .enemies
            .iter()
            .find(|enemy| enemy.behavior.starts_with("boss_") && !enemy.is_dead);
        let boss_panel_y = if let Some(boss) = boss {
            let bw = (w * 0.38)
                .clamp(170.0 * hs, 320.0 * hs)
                .min(w - safe_x * 2.0);
            let bx = (w - bw) * 0.5;
            let bh = 10.0 * hs;
            let panel_bh = 28.0 * hs;
            let by_panel = auto_rect.y - 7.0 * hs - panel_bh;
            let by = by_panel + 5.0 * hs;
            let frac = (boss.hp as f32 / boss.ai.boss_max_hp.max(boss.max_hp).max(1) as f32)
                .clamp(0.0, 1.0);
            let edge = if boss.ai.rage {
                [255, 85, 70]
            } else {
                [215, 110, 165]
            };
            draw_panel(
                sdf,
                UiRect::new(bx - 6.0 * hs, by_panel, bw + 12.0 * hs, panel_bh),
                6.0 * hs,
                1.2,
                PANEL,
                220,
                edge,
                170,
                1.0 * hs,
            );
            let title = boss_title(&boss.behavior);
            text.draw(
                fonts.fit_text(FontId::Head, text_px(9.2), &title, bw - 8.0 * hs),
                FontId::Head,
                text_px(9.2),
                w * 0.5,
                by + bh + 6.5 * hs,
                AlignX::Center,
                AlignY::Center,
                if boss.ai.rage {
                    [255, 130, 100]
                } else {
                    [255, 215, 235]
                },
                255,
                true,
            );
            sdf.panel(
                bx,
                by,
                bw,
                bh,
                3.5 * hs,
                linear_rgba([32, 18, 28], 245, 1.0),
            );
            sdf.panel(
                bx,
                by,
                (bw * frac).max(3.0 * hs),
                bh,
                3.5 * hs,
                linear_rgba(
                    if boss.ai.rage {
                        [255, 70, 60]
                    } else {
                        [230, 75, 135]
                    },
                    250,
                    1.0,
                ),
            );
            for phase in 1..3 {
                let x = bx + bw * phase as f32 / 3.0;
                sdf.line(
                    x,
                    by + 1.0 * hs,
                    x,
                    by + bh - 1.0 * hs,
                    1.4 * hs,
                    linear_rgba([18, 16, 27], 240, 1.0),
                );
            }
            Some(by_panel)
        } else {
            None
        };

        // Current temporary rewards and run relics stay high on the left edge,
        // clear of the move stick even on compact 320-360 dp landscape phones.
        let badge_s = hs * 0.88;
        let status_y = boss_panel_y
            .map(|y| y - 26.0 * badge_s)
            .unwrap_or(auto_rect.y - 30.0 * badge_s);
        let rows =
            self.draw_active_buff_badges(state, safe_left, status_y, badge_s, sdf, add, text);
        let relic_scale = badge_s.min((w - safe_left - safe_right).max(1.0) / 509.0);
        let relic_y = status_y - (28.0 * rows.saturating_sub(1) as f32 + 34.0) * badge_s;
        let left_anchor_top =
            if layout.config.handedness == crate::input::touch::TouchHandedness::Left {
                layout.ultra_button.y + layout.ultra_button.h + 18.0 * d
            } else {
                layout.move_idle[1] + layout.stick_radius() + 12.0 * d
            };
        if relic_y > left_anchor_top {
            self.draw_run_relic_badges(
                state,
                safe_left,
                relic_y,
                relic_scale,
                sdf,
                add,
                text,
                fonts,
            );
        }

        if let Some(toast) = &self.toasts.current {
            let alpha = self.toasts.alpha(rm);
            if alpha > 0.02 {
                let tw = (w * 0.44).clamp(200.0 * hs, 380.0 * hs);
                let th = 42.0 * hs;
                let tx = (w - tw) * 0.5;
                let ty = h * 0.52 - th * 0.5;
                draw_panel(
                    sdf,
                    UiRect::new(tx, ty, tw, th),
                    7.0 * hs,
                    1.3,
                    [12, 22, 36],
                    (230.0 * alpha) as u8,
                    GOLD,
                    (205.0 * alpha) as u8,
                    1.0 * hs,
                );
                text.draw_hdr(
                    fonts.fit_text(FontId::Bold, text_px(10.2), &toast.title, tw - 16.0 * hs),
                    FontId::Bold,
                    text_px(10.2),
                    tx + 9.0 * hs,
                    ty + 27.0 * hs,
                    AlignX::Left,
                    AlignY::Center,
                    GOLD,
                    alpha,
                    true,
                );
                text.draw_hdr(
                    fonts.fit_text(
                        FontId::Regular,
                        text_px(9.2),
                        &toast.subtitle,
                        tw - 16.0 * hs,
                    ),
                    FontId::Regular,
                    text_px(9.2),
                    tx + 9.0 * hs,
                    ty + 12.0 * hs,
                    AlignX::Left,
                    AlignY::Center,
                    TEXT,
                    alpha * 0.92,
                    false,
                );
            }
        }
        // Keep comms inside the open bottom-center lane between left & right control clusters.
        let (lane_left, lane_right) =
            if layout.config.handedness == crate::input::touch::TouchHandedness::Left {
                (
                    layout.dash_button.x + layout.dash_button.w + 10.0 * d,
                    layout.move_idle[0] - layout.stick_radius() - 10.0 * d,
                )
            } else {
                (
                    layout.move_idle[0] + layout.stick_radius() + 10.0 * d,
                    layout.dash_button.x - 10.0 * d,
                )
            };
        let lane_w = (lane_right - lane_left).max(0.0);
        if lane_w >= 145.0 * d {
            self.comms.draw_positioned(
                rm,
                self.pulse_t,
                layout.width as u32,
                layout.height as u32,
                Some((
                    layout.safe_bottom + 4.0 * hs,
                    lane_w.min(360.0 * hs),
                    hs * 0.88,
                )),
                sdf,
                add,
                text,
                fonts,
            );
        }

        if let Some(banner) = banner {
            let progress = (banner.elapsed / banner.duration.max(0.1)).clamp(0.0, 1.0);
            let alpha = if progress < 0.16 {
                progress / 0.16
            } else if progress > 0.8 {
                (1.0 - progress) / 0.2
            } else {
                1.0
            }
            .clamp(0.0, 1.0);
            if alpha > 0.02 {
                let bw = (w * 0.46).min(w - safe_x * 2.0);
                let bh = if banner.subtitle.is_empty() {
                    46.0 * hs
                } else {
                    60.0 * hs
                };
                let rect = UiRect::new((w - bw) * 0.5, h * 0.64 - bh * 0.5, bw, bh);
                draw_panel(
                    sdf,
                    rect,
                    8.0 * hs,
                    1.5,
                    mix_rgb(PANEL, banner.color, 0.12),
                    (222.0 * alpha) as u8,
                    banner.color,
                    (205.0 * alpha) as u8,
                    2.0 * hs,
                );
                text.draw_hdr(
                    fonts.fit_text(FontId::Head, text_px(16.5), &banner.title, bw - 20.0 * hs),
                    FontId::Head,
                    text_px(16.5),
                    w * 0.5,
                    rect.y + bh * 0.63,
                    AlignX::Center,
                    AlignY::Center,
                    mix_rgb(banner.color, [255, 255, 255], 0.35),
                    alpha,
                    true,
                );
                if !banner.subtitle.is_empty() {
                    text.draw_hdr(
                        fonts.fit_text(
                            FontId::Regular,
                            text_px(10.0),
                            &banner.subtitle,
                            bw - 20.0 * hs,
                        ),
                        FontId::Regular,
                        text_px(10.0),
                        w * 0.5,
                        rect.y + bh * 0.26,
                        AlignX::Center,
                        AlignY::Center,
                        TEXT,
                        alpha * 0.94,
                        false,
                    );
                }
            }
        }

        if interactive {
            let (move_vis, aim_vis) = touch.stick_visuals();
            draw_touch_stick(
                sdf,
                add,
                layout.move_idle,
                move_vis,
                layout,
                false,
                false,
                state.auto_shoot,
            );
            draw_touch_stick(
                sdf,
                add,
                layout.aim_idle,
                aim_vis,
                layout,
                true,
                touch.is_aim_firing(),
                state.auto_shoot,
            );
            draw_ability_cluster(
                state,
                [
                    layout.dash_button.center(),
                    layout.boost_button.center(),
                    layout.ultra_button.center(),
                ],
                layout.button_radius,
                d,
                layout.config.sanitized().opacity,
                [
                    touch.is_held(TouchOwner::Dash),
                    touch.is_held(TouchOwner::Boost),
                    touch.is_held(TouchOwner::Ultra),
                ],
                self.pulse_t,
                rm,
                sdf,
                add,
                text,
            );
            let _ = (self.hp_anim, self.shield_anim, self.boost_anim);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        state: &SimState,
        banner: Option<&BannerNotice>,
        view_w: u32,
        view_h: u32,
        sdf: &mut SdfBatch,
        text: &mut TextBatch,
        fonts: &FontPack,
    ) {
        self.draw_with_badges(state, banner, view_w, view_h, sdf, None, text, fonts);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_with_badges(
        &self,
        state: &SimState,
        banner: Option<&BannerNotice>,
        view_w: u32,
        view_h: u32,
        sdf: &mut SdfBatch,
        ui_add: Option<&mut SdfBatch>,
        text: &mut TextBatch,
        fonts: &FontPack,
    ) {
        let mut scratch_add = SdfBatch::default();
        let add_batch = ui_add.unwrap_or(&mut scratch_add);
        let s = ui_scale(view_w, view_h);
        let w = view_w as f32;
        let h = view_h as f32;
        let margin = 14.0 * s;
        let contrast = state.runtime.high_contrast_hud;
        let rm = state.runtime.reduce_motion;

        // ── 1. Bottom-Left Hull / Shield Panel ─────────────────────────
        let panel_w = 248.0 * s;
        let panel_h = 90.0 * s;
        let panel = UiRect::new(margin, margin, panel_w, panel_h);
        draw_panel(sdf, panel, 7.0 * s, 1.6, PANEL, 206, ACCENT, 110, 3.0 * s);
        if self.hp_hit_flash > 0.01 {
            let alpha = (self.hp_hit_flash * 150.0).clamp(0.0, 150.0) as u8;
            sdf.panel_outline(
                panel.x - 1.0 * s,
                panel.y - 1.0 * s,
                panel.w + 2.0 * s,
                panel.h + 2.0 * s,
                8.0 * s,
                1.8 * s,
                linear_rgba(DANGER, alpha, 1.0),
            );
            if !rm {
                add_batch.ellipse_glow(
                    panel.x + panel.w * 0.5,
                    panel.y + panel.h * 0.5,
                    panel.w * 0.6,
                    panel.h * 0.65,
                    2.4,
                    linear_rgba(DANGER, (self.hp_hit_flash * 24.0) as u8, 1.15),
                );
            }
        }

        // ── 1b. Active Buff Vector Badges directly above Hull panel ────
        let badge_y = margin + panel_h + 10.0 * s;
        let badge_rows =
            self.draw_active_buff_badges(state, margin, badge_y, s, sdf, add_batch, text);
        self.draw_run_relic_badges(
            state,
            margin,
            badge_y + badge_rows as f32 * 30.0 * s,
            s,
            sdf,
            add_batch,
            text,
            fonts,
        );

        let bar_x = panel.x + 62.0 * s;
        let bar_w = panel_w - 116.0 * s;
        let bar_h = 11.0 * s;

        let draw_bar = |sdf: &mut SdfBatch,
                        add: &mut SdfBatch,
                        text: &mut TextBatch,
                        y: f32,
                        icon: crate::render::icons::IconId,
                        val_text: String,
                        frac: f32,
                        fill_col: [u8; 3],
                        bg_col: [u8; 3]| {
            crate::render::icons::draw_icon(
                icon,
                panel.x + 24.0 * s,
                y + bar_h * 0.5,
                9.5 * s,
                fill_col,
                0.96,
                self.pulse_t,
                rm,
                sdf,
                add,
            );
            sdf.panel(
                bar_x,
                y,
                bar_w,
                bar_h,
                3.0 * s,
                linear_rgba(bg_col, 235, 1.0),
            );
            if frac > 0.005 {
                sdf.panel(
                    bar_x,
                    y,
                    (bar_w * frac).max(4.0 * s),
                    bar_h,
                    3.0 * s,
                    linear_rgba(fill_col, 245, 1.0),
                );
            }
            let vx = panel.x + panel.w - 10.0 * s;
            let vy = y + bar_h * 0.5;
            if contrast {
                draw_contrast_plate(
                    sdf,
                    fonts,
                    &val_text,
                    FontId::Bold,
                    pt_px(10.0, s, 9.0),
                    vx,
                    vy,
                    AlignX::Right,
                    s,
                );
            }
            text.draw(
                val_text,
                FontId::Bold,
                pt_px(10.0, s, 9.0),
                vx,
                vy,
                AlignX::Right,
                AlignY::Center,
                TEXT,
                255,
                true,
            );
        };

        let hp_col = if self.hp_anim < 0.30 {
            DANGER
        } else if self.hp_anim < 0.55 {
            [235, 190, 75]
        } else {
            [110, 215, 125]
        };
        draw_bar(
            sdf,
            add_batch,
            text,
            panel.y + panel_h - 24.0 * s,
            crate::render::icons::IconId::HudHull,
            format!("{}/{}", state.player.hp.max(0), state.player.max_hp),
            self.hp_anim,
            hp_col,
            [38, 42, 54],
        );
        draw_bar(
            sdf,
            add_batch,
            text,
            panel.y + panel_h - 46.0 * s,
            crate::render::icons::IconId::HudShield,
            format!("{}", state.player.shield),
            self.shield_anim,
            [84, 176, 232],
            [32, 42, 58],
        );
        // Weapon & Skin chips on bottom of health panel
        let wpn_name = state.player.current_weapon.name.to_ascii_uppercase();
        let wpn_col = get_weapon_color(&state.player.current_weapon.projectile_type);
        let mut wpn_label = wpn_name;
        if timed_active(state.player.weapon_until, state.time) {
            let rem = (state.player.weapon_until - state.time).ceil() as i32;
            wpn_label.push_str(&format!(" {}s", rem));
        }
        let crit_pct = ((state.total_weapon_crit_chance(state.player.current_weapon.crit_chance))
            * 100.0)
            .round() as i32;
        if crit_pct > 0 {
            wpn_label.push_str(&format!("  {}%C", crit_pct));
        }
        let chip_y = panel.y + 8.0 * s;
        let chip_h = 22.0 * s;
        let wpn_chip = UiRect::new(panel.x + 9.0 * s, chip_y, 142.0 * s, chip_h);
        draw_panel(
            sdf,
            wpn_chip,
            4.0 * s,
            1.2,
            [14, 24, 38],
            220,
            wpn_col,
            150,
            0.0,
        );
        draw_weapon_reload(
            sdf,
            state,
            wpn_chip.x + 6.0 * s,
            chip_y + 2.5 * s,
            wpn_chip.w - 12.0 * s,
            s,
        );
        crate::render::icons::draw_icon(
            crate::render::icons::IconId::from_weapon(&state.player.current_weapon.key),
            wpn_chip.x + 12.0 * s,
            chip_y + chip_h * 0.5 + 1.0 * s,
            9.5 * s,
            wpn_col,
            1.0,
            self.pulse_t,
            rm,
            sdf,
            add_batch,
        );
        let fitted_wpn = fonts.fit_text(
            FontId::Bold,
            pt_px(9.5, s, 8.0),
            &wpn_label,
            wpn_chip.w - 28.0 * s,
        );
        text.draw(
            fitted_wpn,
            FontId::Bold,
            pt_px(9.5, s, 8.0),
            wpn_chip.x + 24.0 * s,
            chip_y + chip_h * 0.5,
            AlignX::Left,
            AlignY::Center,
            TEXT,
            245,
            false,
        );

        let cluster_radius = 23.0 * s;
        let cluster_spacing = 61.0 * s;
        let cluster_right = w - margin - 31.0 * s;
        let cluster_y = margin + 66.0 * s;
        let cluster_left = cluster_right - cluster_spacing * 2.0 - cluster_radius - 8.0 * s;
        draw_panel(
            sdf,
            UiRect::new(
                cluster_left,
                cluster_y - cluster_radius - 16.0 * s,
                cluster_right + cluster_radius + 8.0 * s - cluster_left,
                2.0 * cluster_radius + 24.0 * s,
            ),
            7.0 * s,
            1.0,
            [8, 18, 30],
            170,
            [73, 112, 137],
            52,
            0.0,
        );
        draw_ability_cluster(
            state,
            [
                [cluster_right - cluster_spacing * 2.0, cluster_y],
                [cluster_right - cluster_spacing, cluster_y],
                [cluster_right, cluster_y],
            ],
            cluster_radius,
            s,
            1.0,
            [false; 3],
            self.pulse_t,
            rm,
            sdf,
            add_batch,
            text,
        );
        // ── 3. Top-Center Wave Chip + Status Line ───────────────────────
        let wave_w = 196.0 * s;
        let wave_h = 66.0 * s;
        let wave_rect = UiRect::new(w * 0.5 - wave_w * 0.5, h - margin - wave_h, wave_w, wave_h);
        draw_panel(
            sdf,
            wave_rect,
            7.0 * s,
            1.6,
            PANEL,
            212,
            ACCENT,
            120,
            3.0 * s,
        );

        let wave_title = format!("{}", state.wave);
        let alive_enemies = state.enemies.iter().filter(|e| !e.is_dead).count();
        let countdown = wave_countdown(state);
        let meta_txt = if countdown.is_some() {
            if is_daily_run(state.daily_date.as_deref()) {
                "DAILY".to_string()
            } else {
                state.difficulty.to_ascii_uppercase()
            }
        } else if alive_enemies == 0 && !state.pending_splits.is_empty() {
            "SPLIT INCOMING".to_string()
        } else if state.wave_active && alive_enemies == 0 {
            "DODGE REFLECTION".to_string()
        } else if is_daily_run(state.daily_date.as_deref()) {
            format!("{} LEFT  ·  DAILY", alive_enemies)
        } else {
            format!(
                "{} LEFT  ·  {}",
                alive_enemies,
                state.difficulty.to_ascii_uppercase()
            )
        };
        let title_y = wave_rect.y + wave_h - 16.0 * s;
        crate::render::icons::draw_icon(
            crate::render::icons::IconId::HudWave,
            w * 0.5 - 28.0 * s,
            title_y,
            9.5 * s,
            ACCENT,
            0.96,
            self.pulse_t,
            rm,
            sdf,
            add_batch,
        );
        if contrast {
            draw_contrast_plate(
                sdf,
                fonts,
                &wave_title,
                FontId::Head,
                pt_px(18.0, s, 12.0),
                w * 0.5 + 10.0 * s,
                title_y,
                AlignX::Center,
                s,
            );
        }
        text.draw(
            wave_title,
            FontId::Head,
            pt_px(18.0, s, 12.0),
            w * 0.5 + 10.0 * s,
            title_y,
            AlignX::Center,
            AlignY::Center,
            TEXT,
            255,
            true,
        );
        let fitted_meta = fonts.fit_text(
            FontId::Regular,
            pt_px(10.0, s, 8.0),
            &meta_txt,
            wave_w - 16.0 * s,
        );
        text.draw(
            fitted_meta,
            FontId::Regular,
            pt_px(10.0, s, 8.0),
            w * 0.5,
            wave_rect.y + 8.0 * s,
            AlignX::Center,
            AlignY::Center,
            MUTED,
            235,
            false,
        );
        if let Some((label, remaining, color)) = countdown {
            let px = pt_px(10.0, s, 8.0);
            let width = wave_w - 24.0 * s;
            text.draw(
                fonts.fit_text(FontId::Bold, px, &label, width),
                FontId::Bold,
                px,
                w * 0.5,
                wave_rect.y + 30.0 * s,
                AlignX::Center,
                AlignY::Center,
                color,
                255,
                true,
            );
            let y = wave_rect.y + 18.0 * s;
            sdf.panel(
                w * 0.5 - width * 0.5,
                y,
                width,
                2.0 * s,
                s,
                linear_rgba(color, 60, 1.0),
            );
            if remaining > 0.0 {
                sdf.panel(
                    w * 0.5 - width * remaining * 0.5,
                    y,
                    width * remaining,
                    2.0 * s,
                    s,
                    linear_rgba(color, 245, 1.0),
                );
            }
        } else if state.wave_active && !state.enemy_combo_text.is_empty() {
            let mix_rows: Vec<&str> = state.enemy_combo_text.lines().take(2).collect();
            for (index, row) in mix_rows.iter().enumerate() {
                let row_y = match mix_rows.len() {
                    1 => wave_rect.y + 27.0 * s,
                    _ if index == 0 => wave_rect.y + 34.0 * s,
                    _ => wave_rect.y + 22.0 * s,
                };
                let mix_px = pt_px(8.5, s, 7.0);
                let mix_label = fonts.fit_text(FontId::Bold, mix_px, row, wave_w - 16.0 * s);
                if contrast {
                    draw_contrast_plate(
                        sdf,
                        fonts,
                        &mix_label,
                        FontId::Bold,
                        mix_px,
                        w * 0.5,
                        row_y,
                        AlignX::Center,
                        s,
                    );
                }
                text.draw(
                    mix_label,
                    FontId::Bold,
                    mix_px,
                    w * 0.5,
                    row_y,
                    AlignX::Center,
                    AlignY::Center,
                    [145, 210, 245],
                    245,
                    true,
                );
            }
        }

        // Priority status segments directly under Wave Chip
        let max_sw = (w * 0.52).max(240.0);
        let status_slots = ((max_sw / (82.0 * s)).floor() as usize).clamp(2, 5);
        let status_txt = build_status_line(state, status_slots);
        if !status_txt.is_empty() {
            let fitted_st = fonts.fit_text(FontId::Bold, pt_px(11.0, s, 9.0), &status_txt, max_sw);
            let st_y = wave_rect.y - 16.0 * s;
            if contrast {
                draw_contrast_plate(
                    sdf,
                    fonts,
                    &fitted_st,
                    FontId::Bold,
                    pt_px(11.0, s, 9.0),
                    w * 0.5,
                    st_y,
                    AlignX::Center,
                    s,
                );
            }
            text.draw(
                fitted_st,
                FontId::Bold,
                pt_px(11.0, s, 9.0),
                w * 0.5,
                st_y,
                AlignX::Center,
                AlignY::Center,
                [190, 226, 255],
                245,
                true,
            );
        }

        // ── 4. Top-Right Score Panel + Combo Ring + Toasts ──────────────
        let score_w = 196.0 * s;
        let score_h = 60.0 * s;
        let score_rect = UiRect::new(w - margin - score_w, h - margin - score_h, score_w, score_h);
        draw_panel(
            sdf,
            score_rect,
            7.0 * s,
            1.6,
            PANEL,
            212,
            GOLD,
            120,
            3.0 * s,
        );

        let rx = score_rect.x + score_rect.w - 12.0 * s;
        let score_str = format_score_commas(state.score.score);
        crate::render::icons::draw_icon(
            crate::render::icons::IconId::HudScore,
            score_rect.x + 20.0 * s,
            score_rect.y + score_h - 22.0 * s,
            10.5 * s,
            GOLD,
            0.96,
            self.pulse_t,
            rm,
            sdf,
            add_batch,
        );
        if contrast {
            draw_contrast_plate(
                sdf,
                fonts,
                &score_str,
                FontId::Head,
                pt_px(18.0, s, 12.0),
                rx,
                score_rect.y + score_h - 22.0 * s,
                AlignX::Right,
                s,
            );
        }
        text.draw(
            score_str,
            FontId::Head,
            pt_px(18.0, s, 12.0),
            rx,
            score_rect.y + score_h - 22.0 * s,
            AlignX::Right,
            AlignY::Center,
            [255, 240, 180],
            255,
            true,
        );
        if state.score.combo > 1.001 {
            crate::render::icons::draw_icon(
                crate::render::icons::IconId::HudCombo,
                score_rect.x + 20.0 * s,
                score_rect.y + 13.0 * s,
                8.0 * s,
                [255, 190, 80],
                0.95,
                self.pulse_t,
                rm,
                sdf,
                add_batch,
            );
            let combo_str = format!("x{:.2}", state.score.combo);
            text.draw(
                combo_str,
                FontId::Bold,
                pt_px(10.5, s, 8.5),
                rx,
                score_rect.y + 13.0 * s,
                AlignX::Right,
                AlignY::Center,
                [255, 200, 100],
                245,
                true,
            );
        }

        // Combo Timer Ring beside Score Panel (shrinks or hides smoothly if room < min_reach)
        if state.runtime.enable_combo_ring
            && state.score.combo > 1.001
            && self.combo_ring.frac > 0.005
        {
            let gap = 10.0 * s;
            let base_r = 17.0 * s;
            let thick = (4.0 * s).max(2.0);
            let scale_pulse = 1.0 + 0.16 * self.combo_ring.pulse;
            let reach = (base_r + thick) * scale_pulse;
            let room = ((score_rect.x - gap) - (wave_rect.x + wave_rect.w + gap)) * 0.5;
            if room >= 10.0 * s {
                let r_draw = base_r.min(room - thick).max(6.0);
                let cx = score_rect.x - gap - reach.min(room);
                let cy = score_rect.y + score_h * 0.5;
                sdf.ring(
                    cx,
                    cy,
                    r_draw,
                    r_draw,
                    thick,
                    linear_rgba([36, 44, 58], 185, 1.0),
                );
                sdf.arc(
                    cx,
                    cy,
                    r_draw * scale_pulse,
                    thick,
                    FRAC_PI_2 - self.combo_ring.frac * TAU,
                    self.combo_ring.frac * TAU,
                    linear_rgba([255, 200, 90], 245, 1.0),
                );
            }
        }

        // Achievement / Daily Toast under Score panel (with 3D spinning ToastUnlock chalice!)
        if let Some(toast) = &self.toasts.current {
            let ta = self.toasts.alpha(rm);
            if ta > 0.02 {
                let tw = (score_w + 38.0 * s).max(246.0 * s);
                let th = 48.0 * s;
                let tx = w - margin - tw;
                let ty = score_rect.y - 10.0 * s - th;
                let trect = UiRect::new(tx, ty, tw, th);
                draw_panel(
                    sdf,
                    trect,
                    6.0 * s,
                    1.6,
                    [12, 22, 36],
                    (230.0 * ta) as u8,
                    GOLD,
                    (210.0 * ta) as u8,
                    2.5 * s,
                );
                crate::render::icons::draw_icon(
                    crate::render::icons::IconId::ToastUnlock,
                    tx + 24.0 * s,
                    ty + th * 0.5,
                    14.5 * s,
                    GOLD,
                    ta,
                    self.pulse_t,
                    rm,
                    sdf,
                    add_batch,
                );
                let text_x = tx + 46.0 * s;
                let text_max_w = (tw - 54.0 * s).max(80.0 * s);
                text.draw_hdr(
                    fonts.fit_text(FontId::Head, pt_px(10.5, s, 8.5), &toast.title, text_max_w),
                    FontId::Head,
                    pt_px(10.5, s, 8.5),
                    text_x,
                    ty + th - 15.0 * s,
                    AlignX::Left,
                    AlignY::Center,
                    GOLD,
                    ta,
                    true,
                );
                text.draw_hdr(
                    fonts.fit_text(
                        FontId::Regular,
                        pt_px(9.5, s, 8.0),
                        &toast.subtitle,
                        text_max_w,
                    ),
                    FontId::Regular,
                    pt_px(9.5, s, 8.0),
                    text_x,
                    ty + 14.0 * s,
                    AlignX::Left,
                    AlignY::Center,
                    TEXT,
                    ta * 0.9,
                    false,
                );
            }
        }

        // Compact XP progress bar + Level + Overdrive Fever + active Objective / Synergies
        let xp_frac = (state.xp as f32 / state.xp_next.max(1) as f32).clamp(0.0, 1.0);
        let xp_h = 14.0 * s;
        let xp_rect = UiRect::new(panel.x, panel.y + panel.h + 6.0 * s, panel.w, xp_h);
        sdf.panel(
            xp_rect.x,
            xp_rect.y,
            xp_rect.w,
            xp_rect.h,
            4.0 * s,
            linear_rgba([14, 20, 34], 220, 1.0),
        );
        if xp_frac > 0.01 {
            sdf.panel(
                xp_rect.x + 1.5 * s,
                xp_rect.y + 1.5 * s,
                ((xp_rect.w - 3.0 * s) * xp_frac).max(3.0 * s),
                xp_rect.h - 3.0 * s,
                3.0 * s,
                linear_rgba([110, 242, 212], 235, 1.0),
            );
        }
        let mut xp_label = format!("LV {}  ·  XP {}/{}", state.level, state.xp, state.xp_next);
        let syns = state.mutations.active_synergies();
        if !syns.is_empty() {
            xp_label.push_str("  ·  ");
            xp_label.push_str(&syns.iter().map(|t| t.label()).collect::<Vec<_>>().join("/"));
        }
        text.draw(
            fonts.fit_text(
                FontId::Bold,
                pt_px(8.8, s, 7.5),
                &xp_label,
                xp_rect.w - 8.0 * s,
            ),
            FontId::Bold,
            pt_px(8.8, s, 7.5),
            xp_rect.x + xp_rect.w * 0.5,
            xp_rect.y + xp_rect.h * 0.5,
            AlignX::Center,
            AlignY::Center,
            [244, 252, 255],
            250,
            true,
        );
        let tier = state.score.overdrive_tier();
        if tier != crate::sim::score::OverdriveTier::None {
            let tc = tier.color();
            let badge_txt = format!("{}  {:.1}x", tier.label(), state.score.combo);
            text.draw_hdr(
                badge_txt,
                FontId::Bold,
                pt_px(11.0, s, 9.0),
                w - margin - 6.0 * s,
                h - margin - 114.0 * s,
                AlignX::Right,
                AlignY::Center,
                tc,
                1.0,
                true,
            );
        }
        if let Some(obj) = &state.objective {
            let pill_txt = format!("{}  {:.0}s", obj.label(), obj.time_left());
            let pill_w = 190.0 * s;
            let pill = UiRect::new(
                w * 0.5 - pill_w * 0.5,
                h - margin - 82.0 * s,
                pill_w,
                22.0 * s,
            );
            draw_panel(
                sdf,
                pill,
                6.0 * s,
                1.3,
                [20, 26, 40],
                215,
                [255, 218, 96],
                200,
                1.0 * s,
            );
            text.draw(
                fonts.fit_text(
                    FontId::Bold,
                    pt_px(10.0, s, 8.5),
                    &pill_txt,
                    pill.w - 10.0 * s,
                ),
                FontId::Bold,
                pt_px(10.0, s, 8.5),
                pill.x + pill.w * 0.5,
                pill.y + pill.h * 0.5,
                AlignX::Center,
                AlignY::Center,
                [255, 226, 118],
                250,
                true,
            );
        }

        // ── 5. Boss Health Bar (Bottom-Center above Player/Lower Arena) ──
        if let Some(boss) = state
            .enemies
            .iter()
            .find(|e| e.behavior.starts_with("boss_") && !e.is_dead)
        {
            let frame_right_limit = w - margin - 10.0 * s;
            let frame_left_min = panel.x + panel.w + 14.0 * s;
            let max_boss_w = (frame_right_limit - frame_left_min - 10.0 * s).max(96.0 * s);
            let bw = (380.0 * s).min(w * 0.48).min(max_boss_w);
            let bh = 16.0 * s;
            let max_bx = frame_right_limit - bw - 10.0 * s;
            let bx = (w * 0.5 - bw * 0.5)
                .max(frame_left_min)
                .min(max_bx.max(frame_left_min));
            let by = margin + 12.0 * s;
            let max_hp = boss.ai.boss_max_hp.max(boss.max_hp).max(1);
            let hp_frac = (boss.hp as f32 / max_hp as f32).clamp(0.0, 1.0);

            let frame_rect = UiRect::new(bx - 10.0 * s, by - 8.0 * s, bw + 20.0 * s, bh + 32.0 * s);
            let b_edge = if boss.ai.rage {
                [255, 85, 70]
            } else {
                [215, 110, 165]
            };
            draw_panel(
                sdf,
                frame_rect,
                6.0 * s,
                1.6,
                PANEL,
                210,
                b_edge,
                175,
                3.0 * s,
            );

            let (persona_icon, persona_color) = match boss.ai.persona {
                BossPersona::Aggressive => {
                    (crate::render::icons::IconId::BossAggro, [255, 150, 125])
                }
                BossPersona::Cautious => {
                    (crate::render::icons::IconId::BossCautious, [135, 205, 255])
                }
                BossPersona::Trickster => {
                    (crate::render::icons::IconId::BossTrickster, [210, 155, 255])
                }
            };
            crate::render::icons::draw_icon(
                persona_icon,
                frame_rect.x + 15.0 * s,
                by + bh + 12.0 * s,
                8.5 * s,
                persona_color,
                0.98,
                self.pulse_t,
                rm,
                sdf,
                add_batch,
            );
            let title = boss_title(&boss.behavior);
            let title_px = pt_px(10.5, s, 8.5);
            let title_width = (bw - 88.0 * s).max(48.0 * s);
            text.draw(
                fonts.fit_text(FontId::Head, title_px, &title, title_width),
                FontId::Head,
                title_px,
                frame_rect.x + 28.0 * s,
                by + bh + 12.0 * s,
                AlignX::Left,
                AlignY::Center,
                if boss.ai.rage {
                    [255, 130, 100]
                } else {
                    [255, 215, 235]
                },
                250,
                true,
            );
            // 3 compact phase pips + enraged warning glyph (replaces verbose "PHASE II / III [ENRAGED]")
            let pip_end_x =
                frame_rect.x + frame_rect.w - if boss.ai.rage { 26.0 * s } else { 10.0 * s };
            for phase in 0..3 {
                let active_pip = phase <= self.boss_phase as usize;
                let px = pip_end_x - (2 - phase) as f32 * 14.0 * s - 10.0 * s;
                sdf.panel(
                    px,
                    by + bh + 9.5 * s,
                    10.5 * s,
                    4.5 * s,
                    2.2 * s,
                    linear_rgba(
                        if active_pip {
                            if boss.ai.rage {
                                [255, 105, 85]
                            } else {
                                [255, 145, 185]
                            }
                        } else {
                            [45, 52, 72]
                        },
                        240,
                        1.0,
                    ),
                );
            }
            if boss.ai.rage {
                crate::render::icons::draw_icon(
                    crate::render::icons::IconId::BossEnraged,
                    frame_rect.x + frame_rect.w - 14.0 * s,
                    by + bh + 12.0 * s,
                    8.5 * s,
                    [255, 85, 70],
                    0.98,
                    self.pulse_t,
                    rm,
                    sdf,
                    add_batch,
                );
            }
            let compact = bw < 270.0 * s;
            if bw >= 170.0 * s {
                if let Some(action_label) = boss_action_label(boss) {
                    let row_y = by + bh + 12.0 * s;
                    let cue_w = if compact { 78.0 * s } else { 102.0 * s };
                    let cue_h = 14.0 * s;
                    let cue_x = if compact {
                        frame_rect.x + frame_rect.w - cue_w - 7.0 * s
                    } else {
                        frame_rect.x + (frame_rect.w - cue_w) * 0.52
                    };
                    let cue_col = if boss.ai.rage {
                        [255, 105, 85]
                    } else {
                        [255, 190, 118]
                    };
                    let pulse = if rm {
                        1.0
                    } else {
                        0.78 + 0.22 * (self.pulse_t * 5.0).sin().abs()
                    };
                    let cue_rect = UiRect::new(cue_x, row_y - cue_h * 0.5, cue_w, cue_h);
                    draw_panel(
                        sdf,
                        cue_rect,
                        4.0 * s,
                        1.1,
                        [27, 18, 22],
                        (184.0 * pulse) as u8,
                        cue_col,
                        (145.0 * pulse) as u8,
                        0.8 * s,
                    );
                    let cue_px = pt_px(7.8, s, 6.5);
                    text.draw(
                        fonts.fit_text(FontId::Bold, cue_px, action_label, cue_w - 8.0 * s),
                        FontId::Bold,
                        cue_px,
                        cue_x + cue_w * 0.5,
                        row_y,
                        AlignX::Center,
                        AlignY::Center,
                        cue_col,
                        (240.0 * pulse) as u8,
                        true,
                    );
                }
            }
            sdf.panel(bx, by, bw, bh, 4.0 * s, linear_rgba([32, 18, 28], 240, 1.0));
            if self.boss_lag_hp > hp_frac {
                sdf.panel(
                    bx,
                    by,
                    bw * self.boss_lag_hp,
                    bh,
                    4.0 * s,
                    linear_rgba([255, 225, 210], 170, 1.0),
                );
            }
            if hp_frac > 0.002 {
                let fill_col = if boss.ai.rage {
                    [255, 70, 60]
                } else {
                    [230, 75, 135]
                };
                sdf.panel(
                    bx,
                    by,
                    (bw * hp_frac).max(4.0 * s),
                    bh,
                    4.0 * s,
                    linear_rgba(fill_col, 250, 1.0),
                );
                sdf.line(
                    bx + 2.0 * s,
                    by + bh - 2.0 * s,
                    bx + (bw * hp_frac).max(4.0 * s) - 2.0 * s,
                    by + bh - 2.0 * s,
                    1.0 * s,
                    linear_rgba([255, 220, 232], 150, 1.0),
                );
                if !rm && hp_frac > 0.02 {
                    let edge_x = bx + bw * hp_frac;
                    let glint = 0.45 + 0.55 * (self.pulse_t * 3.2).sin().abs();
                    add_batch.ellipse_glow(
                        edge_x,
                        by + bh * 0.5,
                        10.0 * s,
                        10.0 * s,
                        2.0,
                        linear_rgba(fill_col, (100.0 * glint) as u8, 1.35),
                    );
                }
            }
            // Tick marks divide the health bar into the three combat phases.
            for phase_mark in 1..3 {
                let x = bx + bw * (phase_mark as f32 / 3.0);
                sdf.line(
                    x,
                    by + 1.5 * s,
                    x,
                    by + bh - 1.5 * s,
                    1.6 * s,
                    linear_rgba([18, 16, 27], 235, 1.0),
                );
            }
            let phase_flash = if rm { 0.0 } else { self.boss_phase_flash };
            if phase_flash > 0.01 {
                let pulse = 0.55 + 0.45 * (self.pulse_t * 8.0).sin().abs();
                let alpha = (phase_flash * pulse * 180.0).clamp(0.0, 180.0) as u8;
                sdf.panel_outline(
                    frame_rect.x - 1.5 * s,
                    frame_rect.y - 1.5 * s,
                    frame_rect.w + 3.0 * s,
                    frame_rect.h + 3.0 * s,
                    7.0 * s,
                    2.0 * s,
                    linear_rgba([255, 228, 165], alpha, 1.15),
                );
                add_batch.ellipse_glow(
                    w * 0.5,
                    by + bh * 0.5,
                    bw * 0.45,
                    20.0 * s,
                    2.6,
                    linear_rgba([255, 182, 125], (phase_flash * 34.0) as u8, 1.25),
                );
            }
        }

        // ── 6. Center-Screen Animated Wave / Event / Boss Banner ────────
        if let Some(ban) = banner {
            let p = (ban.elapsed / ban.duration.max(0.1)).clamp(0.0, 1.0);
            let alpha = if p < 0.16 {
                p / 0.16
            } else if p > 0.80 {
                (1.0 - p) / 0.20
            } else {
                1.0
            }
            .clamp(0.0, 1.0);
            if alpha > 0.02 {
                let bw = (420.0 * s).min(w - 40.0);
                let bh = if ban.subtitle.is_empty() {
                    58.0 * s
                } else {
                    78.0 * s
                };
                let bx = w * 0.5 - bw * 0.5;
                let by = h * 0.72 - bh * 0.5;
                let brect = UiRect::new(bx, by, bw, bh);
                draw_panel(
                    sdf,
                    brect,
                    8.0 * s,
                    2.0,
                    mix_rgb(PANEL, ban.color, 0.12),
                    (222.0 * alpha) as u8,
                    ban.color,
                    (210.0 * alpha) as u8,
                    3.0 * s,
                );
                let title_y = if ban.subtitle.is_empty() {
                    by + bh * 0.5
                } else {
                    by + bh * 0.63
                };
                text.draw_hdr(
                    fonts.fit_text(
                        FontId::Head,
                        pt_px(22.0, s, 14.0),
                        &ban.title,
                        bw - 24.0 * s,
                    ),
                    FontId::Head,
                    pt_px(22.0, s, 14.0),
                    w * 0.5,
                    title_y,
                    AlignX::Center,
                    AlignY::Center,
                    mix_rgb(ban.color, [255, 255, 255], 0.35),
                    alpha,
                    true,
                );
                if !ban.subtitle.is_empty() {
                    text.draw_hdr(
                        fonts.fit_text(
                            FontId::Bold,
                            pt_px(12.0, s, 9.5),
                            &ban.subtitle,
                            bw - 24.0 * s,
                        ),
                        FontId::Bold,
                        pt_px(12.0, s, 9.5),
                        w * 0.5,
                        by + bh * 0.28,
                        AlignX::Center,
                        AlignY::Center,
                        TEXT,
                        alpha * 0.92,
                        true,
                    );
                }
            }
        }
        self.comms.draw(
            rm,
            self.pulse_t,
            view_w,
            view_h,
            sdf,
            add_batch,
            text,
            fonts,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_touch_stick(
    sdf: &mut SdfBatch,
    add: &mut SdfBatch,
    idle: [f32; 2],
    active: Option<([f32; 2], [f32; 2])>,
    layout: TouchLayout,
    is_aim: bool,
    aim_firing: bool,
    auto_shoot: bool,
) {
    let radius = layout.stick_radius();
    let d = layout.density;
    let dz = layout.config.sanitized().deadzone;
    let is_fixed = layout.config.stick_mode == crate::input::touch::TouchStickMode::Fixed;
    let base_color = if !is_aim {
        [95, 212, 248]
    } else if auto_shoot {
        [130, 224, 255]
    } else if aim_firing {
        [255, 132, 72]
    } else {
        [255, 202, 98]
    };

    let opacity = layout.config.sanitized().opacity;
    let (origin, current, alpha) = if let Some((origin, current)) = active {
        (origin, current, (0.92 * opacity).clamp(0.45, 0.96))
    } else {
        (idle, idle, (if is_fixed { 0.46 } else { 0.30 }) * opacity)
    };

    let dx = current[0] - origin[0];
    let dy = current[1] - origin[1];
    let mag = (dx * dx + dy * dy).sqrt();
    let norm = (mag / radius.max(1.0)).clamp(0.0, 1.0);
    let outside_dz = active.is_some() && norm > dz;
    let scale = if mag > radius && mag > 0.001 {
        radius / mag
    } else {
        1.0
    };
    let knob = [origin[0] + dx * scale, origin[1] + dy * scale];
    let knob_r = (radius * 0.34).clamp(13.0 * d, 22.0 * d);

    // Subtle frosted base disc
    sdf.circle(
        origin[0],
        origin[1],
        radius,
        linear_rgba([7, 18, 31], (alpha * 74.0) as u8, 1.0),
    );
    // Outer ring with crisp cardinal ticks for fast angular orientation
    sdf.ring(
        origin[0],
        origin[1],
        radius,
        radius,
        (1.8 * d).max(1.2),
        linear_rgba(base_color, (alpha * 225.0) as u8, 1.0),
    );
    let tick_in = radius - 5.5 * d;
    let tick_out = radius + 0.5 * d;
    for dir in [[1.0_f32, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]] {
        sdf.line(
            origin[0] + dir[0] * tick_in,
            origin[1] + dir[1] * tick_in,
            origin[0] + dir[0] * tick_out,
            origin[1] + dir[1] * tick_out,
            (1.3 * d).max(1.0),
            linear_rgba(base_color, (alpha * 165.0) as u8, 1.0),
        );
    }

    // Truthful deadzone indicator ring
    let dz_r = (radius * dz).max(3.0 * d);
    sdf.ring(
        origin[0],
        origin[1],
        dz_r,
        dz_r,
        (1.0 * d).max(0.9),
        linear_rgba(base_color, (alpha * 120.0) as u8, 1.0),
    );

    // In manual mode, mark the exact raw deflection where firing engages
    if is_aim && !auto_shoot {
        let fire_r = radius * layout.config.aim_fire_raw_on();
        sdf.ring(
            origin[0],
            origin[1],
            fire_r,
            fire_r,
            (1.2 * d).max(1.0),
            linear_rgba(
                if aim_firing {
                    [255, 132, 72]
                } else {
                    [255, 202, 98]
                },
                (alpha * if aim_firing { 215.0 } else { 130.0 }) as u8,
                1.0,
            ),
        );
    }

    if outside_dz && mag > 0.001 {
        let angle = dy.atan2(dx);
        let sweep = 0.52 + 0.34 * norm;
        sdf.arc(
            origin[0],
            origin[1],
            radius + 1.5 * d,
            (2.8 * d).max(2.0),
            angle - sweep * 0.5,
            sweep,
            linear_rgba(base_color, 235, 1.0),
        );
        sdf.line(
            origin[0],
            origin[1],
            knob[0],
            knob[1],
            (2.4 * d).max(1.6),
            linear_rgba(base_color, 135, 1.0),
        );
        add.glow(
            knob[0],
            knob[1],
            knob_r * 1.15,
            1.6,
            linear_rgba(base_color, if aim_firing { 78 } else { 52 }, 1.15),
        );
    }

    sdf.circle(
        knob[0],
        knob[1],
        knob_r,
        linear_rgba([10, 24, 40], (alpha * 220.0) as u8, 1.0),
    );
    sdf.ring(
        knob[0],
        knob[1],
        knob_r,
        knob_r,
        (2.0 * d).max(1.4),
        linear_rgba(base_color, (alpha * 255.0) as u8, 1.0),
    );
    sdf.circle(
        knob[0],
        knob[1],
        (knob_r * 0.28).max(3.0 * d),
        linear_rgba(
            base_color,
            (alpha * if outside_dz { 235.0 } else { 165.0 }) as u8,
            1.0,
        ),
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_ability_cluster(
    state: &SimState,
    centers: [[f32; 2]; 3],
    radius: f32,
    scale: f32,
    opacity: f32,
    pressed: [bool; 3],
    pulse_t: f32,
    reduce_motion: bool,
    sdf: &mut SdfBatch,
    add: &mut SdfBatch,
    text: &mut TextBatch,
) {
    let op = opacity.clamp(0.30, 1.0);
    let dash_color = [105, 218, 252];
    let boost_color = [255, 145, 45];
    let ultra_color = ULTRA_BEAM_COLOR;
    let dash_charges = state.player.dash_charges.max(0);
    let dash_max = state.player.dash_max_charges.max(1);
    let dash_cd = (state.player.dash_cooldown - state.time).max(0.0);
    let dash_progress = if dash_charges >= dash_max {
        1.0
    } else if state.player.dash_cooldown_duration > 0.0 {
        (1.0 - dash_cd / state.player.dash_cooldown_duration).clamp(0.0, 1.0)
    } else if dash_charges > 0 {
        1.0
    } else {
        0.0
    };
    let dash_ready = dash_charges > 0;

    let infinite_boost = state.has_infinite_boost();
    let boost_energy = if infinite_boost {
        1.0
    } else {
        (state.player.boost_energy / state.player.boost_max_energy.max(1.0)).clamp(0.0, 1.0)
    };
    let boost_ready = infinite_boost || boost_energy >= 0.995;

    let ultra_cd = (state.player.ultra_cd_until - state.time).max(0.0);
    let ultra_progress = ultra_cooldown_fraction(
        state.player.ultra_charges,
        ultra_cd,
        state.player.ultra_cd_duration,
        state.player.ultra_cd_until > 0.0,
    );
    let ultra_ready = state.player.ultra_charges > 0 && ultra_cd <= 0.0;
    let ultra_variant = state.player.ultra_variant_idx % 3;
    let holding = state.player.ultra_hold_armed && state.player.ultra_charges >= 3;
    let hold_tier = if holding {
        if state.player.ultra_charges >= 4 {
            4
        } else {
            3
        }
    } else {
        0
    };
    let hold_progress = if holding {
        (state.player.ultra_charge_t / ULTRA_HOLD_SECONDS).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let btn_scale = scale * (radius / (30.0 * scale.max(1.0))).clamp(0.65, 1.2);
    for kind in 0..3 {
        let center = centers[kind];
        let (label, color, ready, progress) = match kind {
            0 => ("DASH", dash_color, dash_ready, dash_progress),
            1 => ("BOOST", boost_color, boost_ready, boost_energy),
            _ => ("ULTRA", ultra_color, ultra_ready, ultra_progress),
        };
        let pulse = if ready && !reduce_motion {
            0.94 + 0.06 * (pulse_t * 4.0).sin().max(0.0)
        } else {
            1.0
        };
        let button_radius = radius * if pressed[kind] { 0.94 } else { pulse };
        let btn_op = if pressed[kind] {
            (op + 0.18).min(1.0)
        } else {
            op
        };
        let glow_alpha = ((if ready { 225.0 } else { 145.0 }) * btn_op) as u8;
        sdf.circle(
            center[0],
            center[1],
            button_radius,
            linear_rgba(
                [10, 21, 35],
                ((if pressed[kind] { 245.0 } else { 218.0 }) * btn_op) as u8,
                1.0,
            ),
        );
        sdf.ring(
            center[0],
            center[1],
            button_radius,
            button_radius,
            (2.1 * btn_scale).max(1.3),
            linear_rgba(color, glow_alpha, 1.0),
        );
        if ready && !reduce_motion {
            add.glow(
                center[0],
                center[1],
                button_radius + 4.5 * btn_scale,
                1.7,
                linear_rgba(color, 58, 1.15),
            );
        }

        let ring_radius = button_radius + 3.6 * btn_scale;
        if kind == 1 {
            let segments = 8;
            let step = TAU / segments as f32;
            let gap = 0.07;
            for segment in 0..segments {
                let start = FRAC_PI_2 - (segment + 1) as f32 * step + gap * 0.5;
                let sweep = step - gap;
                sdf.arc(
                    center[0],
                    center[1],
                    ring_radius,
                    (2.3 * btn_scale).max(1.4),
                    start,
                    sweep,
                    linear_rgba([61, 48, 34], 225, 1.0),
                );
                let segment_fill = (progress * segments as f32 - segment as f32).clamp(0.0, 1.0);
                if segment_fill > 0.001 {
                    sdf.arc(
                        center[0],
                        center[1],
                        ring_radius,
                        (2.3 * btn_scale).max(1.4),
                        start,
                        sweep * segment_fill,
                        linear_rgba(color, 235, 1.0),
                    );
                }
            }
        } else {
            sdf.ring(
                center[0],
                center[1],
                ring_radius,
                ring_radius,
                (1.9 * btn_scale).max(1.2),
                linear_rgba([44, 57, 72], 210, 1.0),
            );
            if progress > 0.002 {
                let ring_color = if kind == 2 { ultra_color } else { color };
                sdf.arc(
                    center[0],
                    center[1],
                    ring_radius,
                    (2.5 * btn_scale).max(1.5),
                    FRAC_PI_2 - progress * TAU,
                    progress * TAU,
                    linear_rgba(
                        ring_color,
                        if kind == 2 {
                            ultra_ready_alpha(ultra_ready, pulse_t, reduce_motion)
                        } else {
                            225
                        },
                        1.0,
                    ),
                );
            }
        }

        if kind == 2 && state.player.ultra_charges >= 3 {
            let hold_color = if state.player.ultra_charges >= 4 {
                GOLD
            } else {
                [105, 244, 255]
            };
            sdf.ring(
                center[0],
                center[1],
                button_radius + 7.2 * btn_scale,
                button_radius + 7.2 * btn_scale,
                (1.4 * btn_scale).max(1.0),
                linear_rgba(hold_color, if holding { 115 } else { 60 }, 1.0),
            );
            if holding && hold_progress > 0.002 {
                sdf.arc(
                    center[0],
                    center[1],
                    button_radius + 7.2 * btn_scale,
                    (2.6 * btn_scale).max(1.6),
                    FRAC_PI_2 - hold_progress * TAU,
                    hold_progress * TAU,
                    linear_rgba(hold_color, 250, 1.0),
                );
            }
        }

        if kind == 0 {
            draw_charge_pips(
                sdf,
                center[0],
                center[1] + button_radius * 0.62,
                btn_scale,
                dash_charges,
                dash_max,
                dash_color,
            );
        } else if kind == 2 {
            draw_charge_pips(
                sdf,
                center[0],
                center[1] + button_radius * 0.62,
                btn_scale,
                state.player.ultra_charges,
                state.player.ultra_max_charges,
                ultra_color,
            );
        }

        let variant_color = match ultra_variant {
            0 => ULTRA_BEAM_COLOR,
            1 => [255, 180, 180],
            _ => [135, 230, 255],
        };
        let icon_color = if kind == 2 && holding {
            if hold_tier == 4 {
                GOLD
            } else {
                [105, 244, 255]
            }
        } else if kind == 2 {
            variant_color
        } else {
            color
        };
        draw_ability_icon(
            sdf,
            add,
            center,
            10.5 * btn_scale,
            icon_color,
            kind,
            ultra_variant,
            hold_tier,
            infinite_boost,
            pulse_t,
            reduce_motion,
        );

        let value = match kind {
            1 if infinite_boost => String::new(),
            0 if !dash_ready => format!("{:.1}s", (dash_cd * 10.0).ceil() / 10.0),
            2 if ultra_cd > 0.0 => format!("{:.1}s", (ultra_cd * 10.0).ceil() / 10.0),
            1 => format!("{}%", (boost_energy * 100.0).round() as i32),
            2 if holding && hold_tier == 4 => "CAT".to_string(),
            2 if holding => "WAVE".to_string(),
            2 => match ultra_variant {
                0 => "BEAM".to_string(),
                1 => "TRI".to_string(),
                _ => "SHOCK".to_string(),
            },
            _ => String::new(),
        };
        if !value.is_empty() {
            let value_color = if kind == 1 && boost_energy <= 0.12 && !infinite_boost {
                DANGER
            } else {
                icon_color
            };
            text.draw(
                value,
                FontId::Bold,
                (6.8 * btn_scale).max(6.2 * scale) * (96.0 / 72.0),
                center[0],
                center[1] - 9.2 * btn_scale,
                AlignX::Center,
                AlignY::Center,
                value_color,
                245,
                true,
            );
        }
        // Keep Dash's label below and Boost/Ultra labels above so arc neighbors never collide.
        let label_y = if kind == 0 {
            center[1] - radius - (10.5 * btn_scale).max(8.5 * scale)
        } else {
            center[1] + radius + (11.5 * btn_scale).max(9.0 * scale)
        };
        text.draw(
            label,
            FontId::Bold,
            (7.6 * btn_scale).max(6.6 * scale) * (96.0 / 72.0),
            center[0],
            label_y,
            AlignX::Center,
            AlignY::Center,
            if ready { TEXT } else { MUTED },
            235,
            true,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_ability_icon(
    sdf: &mut SdfBatch,
    add: &mut SdfBatch,
    center: [f32; 2],
    size: f32,
    color: [u8; 3],
    kind: usize,
    variant: usize,
    hold_tier: i32,
    infinite_boost: bool,
    time: f32,
    reduce_motion: bool,
) {
    let icon_id = if kind == 0 {
        crate::render::icons::IconId::AbDash
    } else if kind == 1 {
        if infinite_boost {
            crate::render::icons::IconId::AbBoostInf
        } else {
            crate::render::icons::IconId::AbBoost
        }
    } else if hold_tier == 3 {
        crate::render::icons::IconId::AbUltraWave
    } else if hold_tier == 4 {
        crate::render::icons::IconId::AbUltraCataclysm
    } else if variant == 0 {
        crate::render::icons::IconId::AbUltraBeam
    } else if variant == 1 {
        crate::render::icons::IconId::AbUltraTri
    } else {
        crate::render::icons::IconId::AbUltraShock
    };
    let y = center[1] + size * 0.22;
    crate::render::icons::draw_icon(
        icon_id,
        center[0],
        y,
        size * 0.96,
        color,
        0.98,
        time,
        reduce_motion,
        sdf,
        add,
    );
}

fn boss_action_label(boss: &crate::sim::enemy::Enemy) -> Option<&'static str> {
    match (boss.behavior.as_str(), boss.ai.sub_state) {
        ("boss_womb_core", EnemySubState::WombPulseTelegraph) => Some("PULSE WARNING"),
        ("boss_thunder", EnemySubState::ThunderTeleportOut) => Some("PHASING OUT"),
        ("boss_thunder", EnemySubState::ThunderTeleportIn) => Some("STORM ARRIVAL"),
        ("boss_thunder", EnemySubState::ThunderWindup) => Some("RING CHARGE"),
        ("boss_thunder", EnemySubState::ThunderAttack) => Some("LIGHTNING STRIKE"),
        ("boss_laser", EnemySubState::LaserCharge) => Some("BEAM LOCK"),
        ("boss_laser", EnemySubState::LaserAttack) => Some("BEAM SWEEP"),
        ("boss_brute", EnemySubState::BruteTelegraph) => Some("CHARGE WINDUP"),
        ("boss_brute", EnemySubState::BruteCharge) => Some("CHARGING"),
        ("boss_brute", EnemySubState::BruteStun) => Some("STUNNED"),
        ("boss_eclipse_archon", EnemySubState::EclipseCharge) => Some("ORBIT CHARGE"),
        ("boss_eclipse_archon", EnemySubState::EclipseBurst) => Some("NOVA BURST"),
        ("boss_eclipse_archon", EnemySubState::EclipseEscape) => Some("PHASE SHIFT"),
        ("boss_swarmqueen", EnemySubState::QueenBroodTelegraph) => Some("BROOD PODS"),
        ("boss_swarmqueen", EnemySubState::QueenSwarmTelegraph) => Some("SWARM BURST"),
        ("boss_swarmqueen", EnemySubState::QueenVolleyTelegraph) => Some("PLASMA FAN"),
        ("boss_trapmaster", EnemySubState::TrapmasterTelegraph) => Some("SPIKE ARRAY"),
        ("boss_abyss_gaze", EnemySubState::AbyssTelegraph) => Some("VOID SALVO"),
        _ if boss.attack_cd > 0.0 && boss.attack_cd <= 0.5 => match boss.behavior.as_str() {
            "boss_trapmaster" => Some("TRAP ARRAY"),
            "boss_abyss_gaze" => Some("VOID SALVO"),
            "boss_womb_core" => Some("PULSE WARNING"),
            _ => None,
        },
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_contrast_plate(
    sdf: &mut SdfBatch,
    fonts: &FontPack,
    txt: &str,
    font: FontId,
    px: f32,
    x: f32,
    y: f32,
    align_x: AlignX,
    s: f32,
) {
    if txt.trim().is_empty() {
        return;
    }
    let (tw, th) = fonts.measure(font, px, txt);
    let pad_x = 5.0 * s;
    let pad_y = 2.0 * s;
    let left = match align_x {
        AlignX::Left => x,
        AlignX::Center => x - tw * 0.5,
        AlignX::Right => x - tw,
    };
    sdf.panel(
        left - pad_x,
        y - th * 0.45 - pad_y,
        tw + pad_x * 2.0,
        th * 0.85 + pad_y * 2.0,
        3.0 * s,
        linear_rgba([6, 10, 18], 210, 1.0),
    );
}

fn build_status_line(state: &SimState, max_segments: usize) -> String {
    let mut segs: Vec<String> = Vec::new();
    if is_daily_run(state.daily_date.as_deref()) {
        let names = mutator_names(&state.mutators).join("/");
        segs.push(format!(
            "DAILY {names} {}",
            format_score_mult(combined_score_multiplier(&state.mutators))
        ));
    } else if !state.mutators.is_empty() {
        let names = mutator_names(&state.mutators).join("/");
        segs.push(format!(
            "MOD {names} {}",
            format_score_mult(combined_score_multiplier(&state.mutators))
        ));
    }
    let build = format_perm_hud(&state.run_permanent_rewards);
    if !build.is_empty() {
        segs.push(build);
    }

    let mut transient: Vec<String> = Vec::new();
    if let Some(ev) = &state.arena_event {
        let st = ev.status_text();
        if !st.is_empty() {
            transient.push(st);
        }
    }
    if timed_active(state.player.time_slow_until, state.time) {
        transient.push(format!(
            "Slow {}s",
            (state.player.time_slow_until - state.time).ceil() as i32
        ));
    }
    if timed_active(state.player.magnet_until, state.time) {
        transient.push(format!(
            "Magnet {}s",
            (state.player.magnet_until - state.time).ceil() as i32
        ));
    }
    if state.chain.is_active(state.time) {
        transient.push(format!(
            "Chain {}s",
            (state.chain.until - state.time).ceil() as i32
        ));
    }
    if timed_active(state.player.ricochet_until, state.time) {
        transient.push(format!(
            "Ricochet {}s",
            (state.player.ricochet_until - state.time).ceil() as i32
        ));
    }
    if timed_active(state.player.homing_until, state.time) {
        transient.push(format!(
            "Homing {}s",
            (state.player.homing_until - state.time).ceil() as i32
        ));
    }
    let rep = state.repulsor.format_hud(state.time);
    if !rep.is_empty() {
        transient.push(rep);
    }
    if timed_active(state.player.laser_until, state.time) {
        transient.push(format!(
            "Laser {}s",
            (state.player.laser_until - state.time).ceil() as i32
        ));
    }
    if timed_active(state.player.vortex_until, state.time) {
        transient.push(format!(
            "Vortex {}s",
            (state.player.vortex_until - state.time).ceil() as i32
        ));
    }
    if state.drone.active && timed_active(state.player.drone_until, state.time) {
        transient.push(format!(
            "Drone {}s",
            (state.player.drone_until - state.time).ceil() as i32
        ));
    }
    if !state.active_temp_rewards.is_empty() {
        let boons = format_temp_hud(&state.active_temp_rewards);
        if !boons.is_empty() {
            transient.push(boons);
        }
    }
    if !state.auto_shoot {
        transient.push("AUTO-FIRE OFF".to_string());
    }

    let slots = max_segments.max(1).saturating_sub(segs.len());
    let has_overflow = transient.len() > slots;
    let visible_transient = if has_overflow {
        slots.saturating_sub(1)
    } else {
        slots
    };
    segs.extend(transient.iter().take(visible_transient).cloned());
    let hidden = transient.len().saturating_sub(visible_transient);
    if hidden > 0 {
        let summary = format!("+{hidden} ACTIVE");
        if segs.len() < max_segments.max(1) {
            segs.push(summary);
        } else if let Some(last) = segs.last_mut() {
            last.push_str(" · ");
            last.push_str(&summary);
        }
    }
    segs.join("  ·  ")
}

pub fn format_score_commas(val: i32) -> String {
    let s = val.abs().to_string();
    let mut out = String::new();
    for (idx, ch) in s.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if val < 0 {
        out.push('-');
    }
    out.chars().rev().collect()
}
