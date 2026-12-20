use std::f32::consts::TAU;

use crate::input::glyphs::InputDevice;
use crate::input::touch::{
    TouchHandedness, TouchStickMode, TOUCH_DEADZONE_MAX, TOUCH_DEADZONE_MIN, TOUCH_DEADZONE_STEP,
    TOUCH_OPACITY_MAX, TOUCH_OPACITY_MIN, TOUCH_OPACITY_STEP, TOUCH_SCALE_MAX, TOUCH_SCALE_MIN,
    TOUCH_SCALE_STEP,
};
use crate::render::icons::{draw_icon, draw_title_crest, IconId};
use crate::render::sdf::{linear_rgba, mix_rgb, SdfBatch};
use crate::render::text::{AlignX, AlignY, FontId, FontPack, TextBatch};
use crate::save::progress::DailyEntry;
use crate::save::scores::SubmitOutcome;
use crate::save::settings::{UserSettings, GAMEPAD_DEADZONE_MAX, GAMEPAD_DEADZONE_MIN};
use crate::sim::achievements::ACHIEVEMENTS;
use crate::sim::config::{
    elite_affix_color, enemy_color, powerup_color, ARENA_MARGIN_MAX, ARENA_MARGIN_MIN,
    BOSS_RAGE_COOLDOWN_MULT, BOSS_RAGE_EXTRA_PROJECTILES, BOSS_RAGE_HP_FRAC, ELITE_MENDER_HEAL,
    ELITE_MENDER_INTERVAL, ELITE_MENDER_RADIUS, ELITE_REFLECT_COOLDOWN, ELITE_SHIELDED_HP_FRAC,
    ELITE_SPLIT_COUNT, ELITE_SPLIT_HP_FRAC, ELITE_SWIFT_SPEED_MULT, ELITE_VOLATILE_BLAST_DAMAGE,
    ELITE_VOLATILE_BLAST_RADIUS, ELITE_WARD_DAMAGE_MULT, ELITE_WARD_RADIUS, GAME_OVER_REVEAL_S,
};
use crate::sim::daily::{daily_seed, DailyResult, DAILY_DIFFICULTY, DAILY_MAP_TYPE};
use crate::sim::mutators::{
    combined_score_multiplier, format_score_mult, mutator_by_id, mutator_names, toggle_selection,
    MUTATORS,
};
use crate::sim::skins::{get_skin, SkinDef, SKINS};
pub use crate::ui::boss_reward::{
    BossRewardAction, BossRewardScreen, BossRewardStep, RewardCardEntry,
};
use crate::ui::hud::format_score_commas;
use crate::ui::theme::{
    draw_button, draw_chip, draw_panel, draw_slider, is_compact_phone, pt_px, ui_density,
    ui_logical_dimensions, ui_safe_rect, ui_scale, ui_scale_cap, ui_scale_height_cap, ButtonStyle,
    UiRect, ACCENT, BACKGROUND, GOLD, MUTED, PANEL, SUCCESS, TEXT,
};

// ---------------------------------------------------------------------------
// Screen Fade Transition
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppScreen {
    Menu,
    Settings,
    Guide,
    Hangar,
    Playing,
    Paused,
    BossReward,
    GameOver,
}

#[derive(Debug, Clone)]
pub struct ScreenFade {
    pub active: bool,
    pub alpha: f32,
    phase_out: bool,
    duration: f32,
    elapsed: f32,
    pending_target: Option<AppScreen>,
    start_daily: bool,
}

impl Default for ScreenFade {
    fn default() -> Self {
        Self::new()
    }
}

impl ScreenFade {
    pub fn new() -> Self {
        Self {
            active: false,
            alpha: 0.0,
            phase_out: true,
            duration: 0.28,
            elapsed: 0.0,
            pending_target: None,
            start_daily: false,
        }
    }

    pub fn trigger(
        &mut self,
        target: AppScreen,
        start_daily: bool,
        reduce_motion: bool,
    ) -> Option<(AppScreen, bool)> {
        if reduce_motion {
            self.active = false;
            self.alpha = 0.0;
            self.pending_target = None;
            return Some((target, start_daily));
        }
        self.active = true;
        self.phase_out = true;
        self.alpha = 0.0;
        self.elapsed = 0.0;
        self.duration = 0.30;
        self.pending_target = Some(target);
        self.start_daily = start_daily;
        None
    }

    /// Returns `Some((target_screen, start_daily))` at the exact peak darkness frame.
    pub fn update(&mut self, dt: f32) -> Option<(AppScreen, bool)> {
        if !self.active {
            return None;
        }
        let half = (self.duration * 0.5).max(0.05);
        self.elapsed += dt;
        let ease = |t: f32| {
            let t = t.clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        if self.phase_out {
            self.alpha = ease(self.elapsed / half);
            if self.elapsed >= half {
                self.phase_out = false;
                self.elapsed = 0.0;
                self.alpha = 1.0;
                return self.pending_target.take().map(|t| (t, self.start_daily));
            }
        } else {
            self.alpha = 1.0 - ease(self.elapsed / half);
            if self.elapsed >= half {
                self.active = false;
                self.alpha = 0.0;
            }
        }
        None
    }
}

// ---------------------------------------------------------------------------
// Main Menu Screen
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuAction {
    None,
    Play,
    PlayDaily,
    OpenHangar,
    OpenSettings,
    OpenGuide,
    Quit,
    MutatorsChanged(Vec<String>),
}

pub struct MenuScreen {
    pub input_device: InputDevice,
    buttons: Vec<ButtonStyle>,
    spotlight_entries: Vec<GuideEntry>,
    skin: &'static SkinDef,
    arena: &'static str,
    auto_fire: bool,
    focus_idx: usize,
    focused_mutator: Option<usize>,
    hovered_mutator: Option<usize>,
    hovered_pos: [f32; 2],
    has_pointer: bool,
    reduce_motion: bool,
    t: f32,
    intro_t: f32,
}

impl Default for MenuScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl MenuScreen {
    pub fn new() -> Self {
        Self {
            input_device: InputDevice::default(),
            skin: &SKINS[0],
            arena: "Circle",
            auto_fire: true,
            spotlight_entries: GuideScreen::enemy_entries(false)
                .into_iter()
                .filter(|entry| is_guide_enemy_model(entry.key))
                .collect(),
            buttons: vec![
                ButtonStyle::new("Play", [55, 130, 195], [95, 185, 255]),
                ButtonStyle::new("Daily Challenge", [95, 95, 180], [150, 150, 255]),
                ButtonStyle::new("Hangar", [70, 125, 160], [115, 185, 235]),
                ButtonStyle::new("Settings", [70, 110, 150], [115, 165, 220]),
                ButtonStyle::new("Guide", [65, 115, 145], [110, 170, 210]),
                ButtonStyle::new("Quit", [135, 65, 80], [205, 95, 115]),
            ],
            focus_idx: 0,
            focused_mutator: None,
            hovered_mutator: None,
            hovered_pos: [0.0, 0.0],
            has_pointer: false,
            reduce_motion: false,
            t: 0.0,
            intro_t: 0.0,
        }
    }

    pub fn set_loadout(&mut self, skin: &str, settings: &UserSettings) {
        self.skin = get_skin(skin).unwrap_or(&SKINS[0]);
        self.arena = MAP_TYPES
            .iter()
            .find(|(key, _)| *key == settings.map_type)
            .map_or("Circle", |(_, name)| *name);
        self.auto_fire = settings.auto_shoot;
    }

    pub fn replay_intro(&mut self, reduce_motion: bool) {
        self.reduce_motion = reduce_motion;
        self.intro_t = if reduce_motion { 1.0 } else { 0.0 };
    }

    pub fn update(&mut self, dt: f32, view_w: u32, view_h: u32, reduce_motion: bool) {
        self.reduce_motion = reduce_motion;
        if !reduce_motion {
            self.t += dt;
            self.intro_t = (self.intro_t + dt).min(1.0);
        }
        let layout = self.layout(view_w, view_h);
        let [mx, my] = self.hovered_pos;
        for (i, b) in self.buttons.iter_mut().enumerate() {
            let rect = menu_button_entry_rect(
                layout.btn_rects[i],
                layout.s,
                self.intro_t,
                i,
                self.reduce_motion,
            );
            let hov = self.has_pointer && rect.contains(mx, my);
            b.focused = !self.has_pointer && self.focused_mutator.is_none() && i == self.focus_idx;
            b.update_hover(hov, dt, reduce_motion);
        }
        self.hovered_mutator = if self.has_pointer {
            layout.mut_rects.iter().enumerate().position(|(i, r)| {
                menu_mutator_entry_rect(*r, layout.s, self.intro_t, i, self.reduce_motion)
                    .contains(mx, my)
            })
        } else {
            None
        };
    }

    pub fn on_mouse_move(&mut self, x: f32, y: f32) {
        self.hovered_pos = [x, y];
        self.has_pointer = true;
    }

    pub fn on_mouse_press(
        &mut self,
        x: f32,
        y: f32,
        view_w: u32,
        view_h: u32,
        selected_mutators: &[String],
    ) -> MenuAction {
        self.hovered_pos = [x, y];
        self.has_pointer = true;
        let layout = self.layout(view_w, view_h);
        let compact = is_compact_phone(view_w, view_h);
        for (i, rect) in layout.btn_rects.iter().enumerate() {
            if compact && i == 5 {
                continue;
            }
            let hit_rect = if compact {
                *rect
            } else {
                menu_button_entry_rect(*rect, layout.s, self.intro_t, i, self.reduce_motion)
            };
            if hit_rect.contains(x, y) {
                self.focused_mutator = None;
                self.focus_idx = i;
                return Self::action_for_btn(i);
            }
        }
        for (i, rect) in layout.mut_rects.iter().enumerate() {
            let hit_rect = if compact {
                *rect
            } else {
                menu_mutator_entry_rect(*rect, layout.s, self.intro_t, i, self.reduce_motion)
            };
            if hit_rect.contains(x, y) {
                if let Some(m) = MUTATORS.get(i) {
                    self.focused_mutator = Some(i);
                    let next = toggle_selection(selected_mutators, m.id);
                    return MenuAction::MutatorsChanged(next);
                }
            }
        }
        MenuAction::None
    }

    pub fn on_key_nav(
        &mut self,
        delta: isize,
        horizontal: isize,
        activate: bool,
        selected_mutators: &[String],
    ) -> MenuAction {
        if delta != 0 || horizontal != 0 || activate {
            self.has_pointer = false;
            self.hovered_mutator = None;
        }
        if let Some(mutator_idx) = self.focused_mutator {
            if horizontal != 0 && !MUTATORS.is_empty() {
                let n = MUTATORS.len() as isize;
                self.focused_mutator =
                    Some((mutator_idx as isize + horizontal).rem_euclid(n) as usize);
            } else if delta < 0 {
                self.focused_mutator = None;
                self.focus_idx = self.buttons.len().saturating_sub(1);
            } else if delta > 0 {
                self.focused_mutator = None;
                self.focus_idx = 0;
            }
            if activate {
                if let Some(m) = self.focused_mutator.and_then(|idx| MUTATORS.get(idx)) {
                    return MenuAction::MutatorsChanged(toggle_selection(selected_mutators, m.id));
                }
            }
            return MenuAction::None;
        }

        if delta != 0 && !self.buttons.is_empty() {
            let n = self.buttons.len() as isize;
            if delta > 0 && self.focus_idx + 1 == self.buttons.len() && !MUTATORS.is_empty() {
                self.focused_mutator = Some(0);
            } else {
                self.focus_idx = ((self.focus_idx as isize) + delta).rem_euclid(n) as usize;
            }
        }
        if activate && self.focused_mutator.is_none() {
            return Self::action_for_btn(self.focus_idx);
        }
        MenuAction::None
    }

    fn action_for_btn(idx: usize) -> MenuAction {
        match idx {
            0 => MenuAction::Play,
            1 => MenuAction::PlayDaily,
            2 => MenuAction::OpenHangar,
            3 => MenuAction::OpenSettings,
            4 => MenuAction::OpenGuide,
            5 => MenuAction::Quit,
            _ => MenuAction::None,
        }
    }

    fn layout(&self, view_w: u32, view_h: u32) -> MenuLayout {
        if is_compact_phone(view_w, view_h) {
            return self.layout_phone(view_w, view_h);
        }
        let w = view_w as f32;
        let h = view_h as f32;
        let s = ui_scale(view_w, view_h).min(ui_scale_height_cap(view_h, 620.0, 0.4, 1.35));
        let (logical_w, logical_h) = ui_logical_dimensions(view_w, view_h);
        let cx = w * 0.5;
        let title_y = (h * 0.855).min(h - 68.0 * s);
        let btn_w = (230.0 * s).min(w * 0.44);
        let btn_h = 44.0 * s;
        let gap = 10.0 * s;
        let top_btn_y = title_y - 102.0 * s;

        let mut btn_rects = Vec::with_capacity(self.buttons.len());
        for i in 0..self.buttons.len() {
            let y = top_btn_y - (i as f32) * (btn_h + gap);
            btn_rects.push(UiRect::new(cx - btn_w * 0.5, y, btn_w, btn_h));
        }

        let mut_y = top_btn_y - (self.buttons.len() as f32) * (btn_h + gap) - 34.0 * s;
        let chip_h = 26.0 * s;
        let chip_gap = 8.0 * s;
        let row_gap = 6.0 * s;
        let cols = if MUTATORS.len() > 5 {
            5
        } else {
            MUTATORS.len().max(1)
        };
        let rows = (MUTATORS.len() + cols - 1) / cols;
        let max_chip_w =
            ((w * 0.88 - chip_gap * ((cols as f32) - 1.0)) / (cols as f32)).max(64.0 * s);
        let chip_w = (126.0 * s).min(max_chip_w);
        let total_w = chip_w * (cols as f32) + chip_gap * (cols.saturating_sub(1) as f32);
        let start_x = cx - total_w * 0.5;
        let mut mut_rects = Vec::with_capacity(MUTATORS.len());
        for i in 0..MUTATORS.len() {
            let r = i / cols;
            let c = i % cols;
            mut_rects.push(UiRect::new(
                start_x + (c as f32) * (chip_w + chip_gap),
                mut_y - (r as f32) * (chip_h + row_gap),
                chip_w,
                chip_h,
            ));
        }
        let lowest_mut_y = mut_y - (rows.saturating_sub(1) as f32) * (chip_h + row_gap);

        MenuLayout {
            s,
            cx,
            title_y,
            btn_rects,
            mut_rects,
            mut_y: lowest_mut_y,
            spotlight_rect: if logical_w >= 820.0 && logical_h >= 500.0 {
                Some(UiRect::new(
                    w - 304.0 * s,
                    (h - 178.0 * s) * 0.5,
                    282.0 * s,
                    178.0 * s,
                ))
            } else {
                None
            },
        }
    }

    fn layout_phone(&self, view_w: u32, view_h: u32) -> MenuLayout {
        let safe = ui_safe_rect(view_w, view_h);
        let d = ui_density();
        let hs = ((safe.h / d) / 360.0).clamp(0.80, 1.12) * d;
        let pad = 10.0 * hs;
        let split_gap = 14.0 * hs;
        let left_w = safe.w * 0.41;
        let right_x = safe.x + left_w + split_gap;
        let right_w = (safe.x + safe.w - right_x).max(160.0 * d);
        let cx = safe.x + left_w * 0.5;

        let gap = 8.0 * hs;
        let chip_h = (28.0 * hs).max(24.0 * d);
        let chip_row_gap = 5.0 * hs;
        let cols = if MUTATORS.len() > 5 {
            5
        } else {
            MUTATORS.len().max(1)
        };
        let rows = (MUTATORS.len() + cols - 1) / cols;
        let mut_bottom_y = safe.y + 18.0 * hs;
        let top_mut_y = mut_bottom_y + (rows.saturating_sub(1) as f32) * (chip_h + chip_row_gap);
        let chip_gap = 5.0 * hs;
        let chip_w = ((right_w - chip_gap * ((cols as f32) - 1.0)) / (cols as f32)).max(28.0 * d);
        let mut mut_rects = Vec::with_capacity(MUTATORS.len());
        for i in 0..MUTATORS.len() {
            let r = i / cols;
            let c = i % cols;
            mut_rects.push(UiRect::new(
                right_x + (c as f32) * (chip_w + chip_gap),
                top_mut_y - (r as f32) * (chip_h + chip_row_gap),
                chip_w,
                chip_h,
            ));
        }

        let actions_top = safe.y + safe.h - pad - 4.0 * hs;
        let actions_bottom = top_mut_y + chip_h + 24.0 * hs;
        let avail_h = (actions_top - actions_bottom).max(132.0 * d);
        let btn_h = ((avail_h - gap * 2.0) / 3.0).clamp(38.0 * d, 54.0 * d);
        let stack_h = btn_h * 3.0 + gap * 2.0;
        let row0_y = actions_bottom + (avail_h - stack_h) * 0.5 + (btn_h + gap) * 2.0;
        let row1_y = row0_y - (btn_h + gap);
        let row2_y = row1_y - (btn_h + gap);
        let half_w = (right_w - gap) * 0.5;

        let btn_rects = vec![
            UiRect::new(right_x, row0_y, right_w, btn_h),
            UiRect::new(right_x, row1_y, half_w, btn_h),
            UiRect::new(right_x + half_w + gap, row1_y, half_w, btn_h),
            UiRect::new(right_x, row2_y, half_w, btn_h),
            UiRect::new(right_x + half_w + gap, row2_y, half_w, btn_h),
            // Quit is omitted on Android; the OS manages exiting the app.
            UiRect::new(-2000.0, -2000.0, 0.0, 0.0),
        ];

        MenuLayout {
            s: hs,
            cx,
            title_y: safe.y + safe.h * 0.60,
            btn_rects,
            mut_rects,
            mut_y: top_mut_y,
            spotlight_rect: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_phone(
        &self,
        ui_alpha: &mut SdfBatch,
        ui_add: &mut SdfBatch,
        ui_text: &mut TextBatch,
        fonts: &FontPack,
        view_w: u32,
        view_h: u32,
        best_score: i32,
        difficulty: &str,
        daily_date: &str,
        daily_mut_id: &str,
        daily_entry: Option<&DailyEntry>,
        selected_mutators: &[String],
        reduce_motion: bool,
    ) {
        let l = self.layout_phone(view_w, view_h);
        let safe = ui_safe_rect(view_w, view_h);
        let d = ui_density();
        let s = l.s;
        let left_w = safe.w * 0.41;
        let right_x = l.btn_rects[0].x;
        let right_w = l.btn_rects[0].w;

        // Left pane: Crest + Title + Loadout card + Best Score
        let left_panel = UiRect::new(
            safe.x + 2.0 * d,
            safe.y + 6.0 * d,
            left_w - 4.0 * d,
            safe.h - 12.0 * d,
        );
        draw_panel(
            ui_alpha,
            left_panel,
            14.0 * s,
            1.4 * d,
            [8, 17, 30],
            188,
            [74, 139, 205],
            96,
            6.0 * s,
        );
        let crest_y = safe.y + safe.h * 0.78;
        draw_title_crest(
            l.cx,
            crest_y,
            20.0 * s,
            self.t,
            reduce_motion,
            self.skin.palette,
            ui_alpha,
            ui_add,
        );
        let pulse = if reduce_motion {
            0.5
        } else {
            0.5 + 0.5 * (self.t * 2.2).sin()
        };
        let title_col = mix_rgb([210, 232, 255], [255, 255, 255], 0.35 + 0.45 * pulse);
        ui_text.draw_hdr(
            "PLOUTO",
            FontId::Head,
            (32.0 * s).clamp(24.0 * d, 42.0 * d),
            l.cx,
            l.title_y,
            AlignX::Center,
            AlignY::Center,
            title_col,
            1.2,
            true,
        );
        ui_text.draw(
            "STELLAR SURVIVAL",
            FontId::Bold,
            (10.5 * s).clamp(9.0 * d, 13.0 * d),
            l.cx,
            l.title_y - 24.0 * s,
            AlignX::Center,
            AlignY::Center,
            mix_rgb(ACCENT, TEXT, 0.4),
            235,
            true,
        );

        let diff_title = match difficulty {
            "easy" => "Easy",
            "hard" => "Hard",
            _ => "Normal",
        };
        let fire_mode = if self.auto_fire {
            "Auto-fire"
        } else {
            "Manual fire"
        };
        let card_y = safe.y + 42.0 * s;
        let card_h = (64.0 * s).min(safe.h * 0.25);
        let loadout_card = UiRect::new(
            left_panel.x + 12.0 * s,
            card_y,
            left_panel.w - 24.0 * s,
            card_h,
        );
        draw_panel(
            ui_alpha,
            loadout_card,
            9.0 * s,
            1.2 * d,
            [11, 23, 39],
            210,
            self.skin.palette.glow,
            95,
            0.0,
        );
        let ship_x = loadout_card.x + 28.0 * s;
        let ship_y = loadout_card.y + loadout_card.h * 0.5;
        crate::render::player_art::draw_character_preview(
            ui_alpha,
            ui_add,
            ship_x,
            ship_y,
            1.05 * s,
            self.t,
            true,
            false,
            &self.skin.palette,
        );
        let info_x = loadout_card.x + 56.0 * s;
        let info_w = (loadout_card.x + loadout_card.w - info_x - 8.0 * s).max(40.0 * d);
        ui_text.draw(
            fonts.fit_text(FontId::Bold, 11.5 * d, self.skin.name, info_w),
            FontId::Bold,
            11.5 * d,
            info_x,
            ship_y + 11.0 * s,
            AlignX::Left,
            AlignY::Center,
            TEXT,
            250,
            true,
        );
        ui_text.draw(
            fonts.fit_text(
                FontId::Regular,
                10.0 * d,
                &format!("{} · {}", self.arena, fire_mode),
                info_w,
            ),
            FontId::Regular,
            10.0 * d,
            info_x,
            ship_y - 9.0 * s,
            AlignX::Left,
            AlignY::Center,
            MUTED,
            235,
            false,
        );

        let best_txt = if best_score > 0 {
            format!("Best ({diff_title}): {}", format_score_commas(best_score))
        } else {
            format!("{diff_title} Mode · Tap Play")
        };
        ui_text.draw(
            best_txt,
            FontId::Bold,
            10.5 * d,
            l.cx,
            safe.y + 22.0 * s,
            AlignX::Center,
            AlignY::Center,
            if best_score > 0 { GOLD } else { MUTED },
            235,
            true,
        );

        // Right pane: Action grid (Play full-width, 2x2 secondary) + Daily badge + Mutators
        let nav_icons = [
            (IconId::NavPlay, [95, 185, 255]),
            (IconId::NavDaily, [150, 150, 255]),
            (IconId::NavHangar, [115, 185, 235]),
            (IconId::NavSettings, [115, 165, 220]),
            (IconId::NavGuide, [110, 170, 210]),
        ];
        for (i, b) in self.buttons.iter().take(5).enumerate() {
            let rect = l.btn_rects[i];
            let btn_px = if i == 0 { 14.5 * d } else { 12.0 * d };
            draw_button(ui_alpha, ui_text, rect, b, btn_px, s);
            if let Some(&(icon_id, tint)) = nav_icons.get(i) {
                draw_icon(
                    icon_id,
                    rect.x + 19.0 * d,
                    rect.y + rect.h * 0.5,
                    if i == 0 { 9.0 * d } else { 7.8 * d },
                    tint,
                    1.0,
                    self.t,
                    reduce_motion,
                    ui_alpha,
                    ui_add,
                );
            }
        }

        let daily_def = mutator_by_id(daily_mut_id);
        let daily_name = daily_def.map(|m| m.name).unwrap_or(daily_mut_id);
        let daily_line = match daily_entry {
            Some(entry) => format!(
                "Daily {daily_date} · {daily_name} · Best {}",
                format_score_commas(entry.score)
            ),
            None => format!("Daily {daily_date} · {daily_name} · No attempt today"),
        };
        ui_text.draw(
            fonts.fit_text(FontId::Regular, 9.8 * d, &daily_line, right_w),
            FontId::Regular,
            9.8 * d,
            right_x + right_w * 0.5,
            l.mut_y + l.mut_rects[0].h + 12.0 * s,
            AlignX::Center,
            AlignY::Center,
            [185, 208, 248],
            230,
            true,
        );

        let mult = combined_score_multiplier(selected_mutators);
        let chip_px = (9.5 * s).clamp(8.5 * d, 11.0 * d);
        for (i, m) in MUTATORS.iter().enumerate() {
            let active = selected_mutators.iter().any(|id| id == m.id);
            let hovered = self.hovered_mutator == Some(i) || self.focused_mutator == Some(i);
            let chip_rect = l.mut_rects[i];
            draw_chip(
                ui_alpha,
                ui_text,
                chip_rect,
                &fonts.fit_text(FontId::Bold, chip_px, m.name, chip_rect.w - 8.0 * d),
                active,
                hovered,
                if active { GOLD } else { ACCENT },
                chip_px,
                s,
                1.0,
            );
        }
        if !selected_mutators.is_empty() {
            ui_text.draw(
                format!("Mutator score {}", format_score_mult(mult)),
                FontId::Bold,
                9.0 * d,
                right_x + right_w * 0.5,
                safe.y + 8.0 * d,
                AlignX::Center,
                AlignY::Center,
                mix_rgb(GOLD, TEXT, 0.35),
                235,
                true,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        ui_alpha: &mut SdfBatch,
        ui_add: &mut SdfBatch,
        ui_text: &mut TextBatch,
        fonts: &FontPack,
        view_w: u32,
        view_h: u32,
        best_score: i32,
        difficulty: &str,
        daily_date: &str,
        daily_mut_id: &str,
        daily_entry: Option<&DailyEntry>,
        selected_mutators: &[String],
        reduce_motion: bool,
    ) {
        if is_compact_phone(view_w, view_h) {
            self.draw_phone(
                ui_alpha,
                ui_add,
                ui_text,
                fonts,
                view_w,
                view_h,
                best_score,
                difficulty,
                daily_date,
                daily_mut_id,
                daily_entry,
                selected_mutators,
                reduce_motion,
            );
            return;
        }
        let l = self.layout(view_w, view_h);
        let s = l.s;
        let w = view_w as f32;
        let h = view_h as f32;

        // Give the action stack a clear home, with enough contrast to stay readable over
        // the moving starfield while leaving the daily challenge and modifier controls open.
        if let (Some(first), Some(last)) = (l.btn_rects.first(), l.btn_rects.last()) {
            let bottom = last.y - 12.0 * s;
            let top = first.y + first.h + 12.0 * s;
            draw_panel(
                ui_alpha,
                UiRect::new(l.cx - 158.0 * s, bottom, 316.0 * s, top - bottom),
                18.0 * s,
                1.2 * s,
                [8, 17, 30],
                170,
                [74, 139, 205],
                86,
                9.0 * s,
            );
            ui_add.line(
                l.cx - 157.0 * s,
                bottom + 18.0 * s,
                l.cx - 157.0 * s,
                top - 18.0 * s,
                2.0 * s,
                linear_rgba([90, 190, 255], 108, 1.35),
            );
        }

        // The main menu previews the same 3D hulls used by the field guide.
        if let Some(brief) = l.spotlight_rect {
            let ship = UiRect::new(w - brief.x - brief.w, brief.y, brief.w, brief.h);
            let glow = self.skin.palette.glow;
            draw_panel(
                ui_alpha,
                ship,
                14.0 * s,
                1.1 * s,
                [8, 18, 30],
                190,
                glow,
                78,
                8.0 * s,
            );
            let left = ship.x + 15.0 * s;
            let top = ship.y + ship.h;
            ui_text.draw(
                "YOUR SHIP",
                FontId::Bold,
                pt_px(11.5, s, 8.5),
                left,
                top - 17.0 * s,
                AlignX::Left,
                AlignY::Center,
                ACCENT,
                245,
                true,
            );
            let px = ship.x + 55.0 * s;
            let py = ship.y + 91.0 * s;
            ui_alpha.circle(px, py, 38.0 * s, linear_rgba([9, 20, 34], 240, 1.0));
            ui_add.ring(
                px,
                py,
                34.0 * s,
                27.0 * s,
                1.6 * s,
                linear_rgba(glow, 145, 1.25),
            );
            crate::render::player_art::draw_character_preview(
                ui_alpha,
                ui_add,
                px,
                py,
                1.48 * s,
                self.t,
                true,
                false,
                &self.skin.palette,
            );
            let x = ship.x + 104.0 * s;
            let available = ship.w - 118.0 * s;
            let name_px = pt_px(13.0, s, 9.5);
            ui_text.draw(
                fonts.fit_text(FontId::Bold, name_px, self.skin.name, available),
                FontId::Bold,
                name_px,
                x,
                top - 51.0 * s,
                AlignX::Left,
                AlignY::Top,
                TEXT,
                250,
                true,
            );
            let detail_px = pt_px(10.5, s, 8.0);
            let mode = if self.auto_fire {
                "Auto-fire"
            } else {
                "Manual fire"
            };
            for (i, line) in [format!("{} arena", self.arena), mode.to_string()]
                .iter()
                .enumerate()
            {
                ui_text.draw(
                    line,
                    FontId::Regular,
                    detail_px,
                    x,
                    top - (75.0 + i as f32 * 18.0) * s,
                    AlignX::Left,
                    AlignY::Top,
                    [198, 213, 232],
                    245,
                    true,
                );
            }
            ui_add.line(
                left,
                ship.y + 32.0 * s,
                ship.x + ship.w - 15.0 * s,
                ship.y + 32.0 * s,
                1.0,
                linear_rgba([110, 190, 235], 82, 1.0),
            );
            let hint = match self.input_device {
                InputDevice::KeyboardMouse => "Press F during a run to toggle auto-fire",
                InputDevice::Touch => "Tap AUTO or MANUAL to switch fire mode",
                InputDevice::Gamepad => "Use the right stick to aim and fire",
            };
            ui_text.draw(
                hint,
                FontId::Regular,
                pt_px(9.0, s, 7.6),
                left,
                ship.y + 16.0 * s,
                AlignX::Left,
                AlignY::Center,
                MUTED,
                225,
                true,
            );

            draw_panel(
                ui_alpha,
                brief,
                14.0 * s,
                1.1 * s,
                [8, 18, 30],
                190,
                [80, 160, 210],
                78,
                8.0 * s,
            );
            let spotlight = if self.spotlight_entries.is_empty() {
                None
            } else {
                let index = if reduce_motion {
                    0
                } else {
                    (self.t.max(0.0) / 6.0).floor() as usize % self.spotlight_entries.len()
                };
                self.spotlight_entries.get(index)
            };
            ui_text.draw(
                "ENEMY SPOTLIGHT",
                FontId::Bold,
                pt_px(11.5, s, 8.5),
                brief.x + 15.0 * s,
                brief.y + brief.h - 17.0 * s,
                AlignX::Left,
                AlignY::Center,
                ACCENT,
                245,
                true,
            );
            if let Some(entry) = spotlight {
                let model_center = [brief.x + 55.0 * s, brief.y + 91.0 * s];
                ui_alpha.circle(
                    model_center[0],
                    model_center[1],
                    38.0 * s,
                    linear_rgba([9, 20, 34], 240, 1.0),
                );
                ui_add.ring(
                    model_center[0],
                    model_center[1],
                    34.0 * s,
                    27.0 * s,
                    1.6 * s,
                    linear_rgba(entry.accent, 145, 1.25),
                );
                let heading = -std::f32::consts::FRAC_PI_4
                    + if reduce_motion {
                        0.0
                    } else {
                        (self.t * 0.32).sin() * 0.22
                    };
                let facing = crate::sim::math::Vec2::new(heading.cos(), heading.sin());
                let model_scale = if is_guide_boss_model(entry.key) {
                    crate::render::models3d::boss_model_preview_fit_scale(entry.key, 32.0 * s)
                } else {
                    crate::render::models3d::enemy_model_preview_fit_scale(entry.key, 32.0 * s)
                };
                if let Some(model_scale) = model_scale {
                    let _model_drawn = draw_guide_model_preview(
                        entry,
                        ui_alpha,
                        ui_add,
                        [model_center[0], model_center[1] - 1.5 * s],
                        facing,
                        model_scale,
                        self.t,
                        reduce_motion,
                    );
                }
                let text_x = brief.x + 104.0 * s;
                let text_w = brief.w - 118.0 * s;
                let name_px = pt_px(13.0, s, 9.5);
                ui_text.draw(
                    fonts.fit_text(
                        FontId::Bold,
                        name_px,
                        entry.name.trim_start_matches("Boss: "),
                        text_w,
                    ),
                    FontId::Bold,
                    name_px,
                    text_x,
                    brief.y + brief.h - 51.0 * s,
                    AlignX::Left,
                    AlignY::Top,
                    TEXT,
                    250,
                    true,
                );
                let brief_px = pt_px(10.0, s, 8.0);
                let tip = spotlight_tip(entry.key);
                for (i, line) in fonts
                    .wrap_lines(FontId::Regular, brief_px, tip, text_w)
                    .iter()
                    .enumerate()
                {
                    ui_text.draw(
                        line,
                        FontId::Regular,
                        brief_px,
                        text_x,
                        brief.y + brief.h - (74.0 + i as f32 * 15.0) * s,
                        AlignX::Left,
                        AlignY::Top,
                        [198, 213, 232],
                        245,
                        true,
                    );
                }
                ui_add.line(
                    brief.x + 15.0 * s,
                    brief.y + 32.0 * s,
                    brief.x + brief.w - 14.0 * s,
                    brief.y + 32.0 * s,
                    1.0,
                    linear_rgba([110, 190, 235], 82, 1.0),
                );
                ui_text.draw(
                    "Open Guide for attack tells and counters",
                    FontId::Regular,
                    pt_px(9.0, s, 7.6),
                    brief.x + 15.0 * s,
                    brief.y + 16.0 * s,
                    AlignX::Left,
                    AlignY::Center,
                    MUTED,
                    225,
                    true,
                );
            } else {
                ui_text.draw(
                    "Enemy dossiers are unavailable.",
                    FontId::Regular,
                    pt_px(10.0, s, 8.0),
                    brief.x + 15.0 * s,
                    brief.y + brief.h - 54.0 * s,
                    AlignX::Left,
                    AlignY::Center,
                    MUTED,
                    220,
                    true,
                );
            }
        }

        // Soft glowing horizon strip behind wordmark
        let horizon_y = l.title_y - 39.0 * s;
        ui_add.line(
            (l.cx - 210.0 * s).max(24.0),
            horizon_y,
            (l.cx + 210.0 * s).min(w - 24.0),
            horizon_y,
            2.2,
            linear_rgba(ACCENT, 130, 1.5),
        );
        ui_add.glow(
            l.cx,
            l.title_y,
            240.0 * s,
            2.2,
            linear_rgba([70, 145, 255], 55, 1.2),
        );

        let pulse = if reduce_motion {
            0.5
        } else {
            0.5 + 0.5 * (self.t * 2.2).sin()
        };
        let title_col = mix_rgb([210, 232, 255], [255, 255, 255], 0.35 + 0.45 * pulse);
        ui_text.draw_hdr(
            "PLOUTO",
            FontId::Head,
            pt_px(44.0, s, 26.0),
            l.cx,
            l.title_y + 10.0 * s,
            AlignX::Center,
            AlignY::Center,
            title_col,
            1.25,
            true,
        );
        ui_text.draw(
            "STELLAR SURVIVAL",
            FontId::Bold,
            pt_px(12.5, s, 9.5),
            l.cx,
            horizon_y + 11.0 * s,
            AlignX::Center,
            AlignY::Center,
            mix_rgb(ACCENT, TEXT, 0.4),
            235,
            true,
        );

        // Live 3D spinning Pod Title Crest above PLOUTO title!
        let crest_y = l.title_y + 61.0 * s;
        draw_title_crest(
            l.cx,
            crest_y,
            24.0 * s,
            self.t,
            reduce_motion,
            self.skin.palette,
            ui_alpha,
            ui_add,
        );

        let diff_title = match difficulty {
            "easy" => "Easy",
            "hard" => "Hard",
            _ => "Normal",
        };
        if best_score > 0 {
            ui_text.draw(
                format!(
                    "Best Score ({diff_title}): {}",
                    format_score_commas(best_score)
                ),
                FontId::Bold,
                pt_px(12.0, s, 9.5),
                w - 22.0 * s,
                h - 20.0 * s,
                AlignX::Right,
                AlignY::Top,
                GOLD,
                235,
                true,
            );
        }

        // Buttons with leading vector action icons
        let nav_icons = [
            (IconId::NavPlay, [95, 185, 255]),
            (IconId::NavDaily, [150, 150, 255]),
            (IconId::NavHangar, [115, 185, 235]),
            (IconId::NavSettings, [115, 165, 220]),
            (IconId::NavGuide, [110, 170, 210]),
            (IconId::NavQuit, [200, 70, 90]),
        ];
        let btn_px = pt_px(16.0, s, 11.5);
        for (i, b) in self.buttons.iter().enumerate() {
            let eased = menu_button_progress(self.intro_t, i, reduce_motion);
            let mut entry_style = b.clone();
            entry_style.alpha *= eased;
            let entry_rect =
                menu_button_entry_rect(l.btn_rects[i], s, self.intro_t, i, reduce_motion);
            draw_button(ui_alpha, ui_text, entry_rect, &entry_style, btn_px, s);
            if let Some(&(icon_id, tint)) = nav_icons.get(i) {
                draw_icon(
                    icon_id,
                    entry_rect.x + 22.0 * s,
                    entry_rect.y + entry_rect.h * 0.5,
                    9.0 * s,
                    tint,
                    eased,
                    self.t,
                    reduce_motion,
                    ui_alpha,
                    ui_add,
                );
            }
        }

        // Daily summary badge right below buttons / above mutators
        let daily_def = mutator_by_id(daily_mut_id);
        let daily_name = daily_def.map(|m| m.name).unwrap_or(daily_mut_id);
        let daily_mult = daily_def
            .map(|m| format_score_mult(m.score_mult))
            .unwrap_or_else(|| "x1.00".to_string());
        let current_daily_record = daily_entry.filter(|entry| {
            entry.rules_version == Some(crate::sim::replay::SIMULATION_RULES_VERSION)
                && entry.seed == daily_seed(daily_date).ok()
                && entry.mutators.len() == 1
                && entry.mutators[0] == daily_mut_id
        });
        let daily_line = match (daily_entry, current_daily_record) {
            (Some(entry), Some(_)) => format!(
                "UTC Daily {daily_date} · {} · {} · {daily_name} {daily_mult} · Best {} (W{wv})",
                DAILY_DIFFICULTY.to_ascii_uppercase(),
                DAILY_MAP_TYPE.to_ascii_uppercase(),
                format_score_commas(entry.score),
                wv = entry.wave,
            ),
            (Some(entry), None) => {
                let context = match entry.rules_version {
                    Some(version) if version != crate::sim::replay::SIMULATION_RULES_VERSION => {
                        format!("prior rules v{version}")
                    }
                    Some(_) => "prior challenge setup".to_string(),
                    None => "legacy rules unknown".to_string(),
                };
                format!(
                    "UTC Daily {daily_date} · {} · {} · {daily_name} {daily_mult} · {context} best {} (W{})",
                    DAILY_DIFFICULTY.to_ascii_uppercase(),
                    DAILY_MAP_TYPE.to_ascii_uppercase(),
                    format_score_commas(entry.score),
                    entry.wave,
                )
            }
            (None, _) => format!(
                "UTC Daily {daily_date} · {} · {} · {daily_name} {daily_mult} · No attempt today",
                DAILY_DIFFICULTY.to_ascii_uppercase(),
                DAILY_MAP_TYPE.to_ascii_uppercase(),
            ),
        };
        ui_text.draw(
            fonts.fit_text(
                FontId::Regular,
                pt_px(11.5, s, 9.5),
                &daily_line,
                (w - 36.0 * s).max(220.0),
            ),
            FontId::Regular,
            pt_px(11.5, s, 9.5),
            l.cx,
            l.mut_y + 42.0 * s,
            AlignX::Center,
            AlignY::Center,
            [185, 208, 248],
            230,
            true,
        );
        if let Some(definition) = daily_def {
            let effect_line = format!("DAILY MODIFIER · {}", definition.description);
            let effect_px = pt_px(10.0, s, 8.5);
            ui_text.draw(
                fonts.fit_text(
                    FontId::Regular,
                    effect_px,
                    &effect_line,
                    (w - 36.0 * s).max(220.0),
                ),
                FontId::Regular,
                effect_px,
                l.cx,
                l.mut_y + 58.0 * s,
                AlignX::Center,
                AlignY::Center,
                mix_rgb(GOLD, TEXT, 0.38),
                220,
                true,
            );
        }

        // Mutators chip row with live 3D spinning mutator crystals!
        let mult = combined_score_multiplier(selected_mutators);
        let chip_px = pt_px(10.5, s, 8.5);
        for (i, m) in MUTATORS.iter().enumerate() {
            let active = selected_mutators.iter().any(|id| id == m.id);
            let hovered = self.hovered_mutator == Some(i) || self.focused_mutator == Some(i);
            let chip_eased = menu_mutator_progress(self.intro_t, i, reduce_motion);
            if chip_eased > 0.01 {
                let chip_rect =
                    menu_mutator_entry_rect(l.mut_rects[i], s, self.intro_t, i, reduce_motion);
                draw_chip(
                    ui_alpha,
                    ui_text,
                    chip_rect,
                    m.name,
                    active,
                    hovered,
                    if active { GOLD } else { ACCENT },
                    chip_px,
                    s,
                    chip_eased,
                );
                if let Some(mut_icon) = IconId::from_mutator(m.id) {
                    draw_icon(
                        mut_icon,
                        chip_rect.x + 15.0 * s,
                        chip_rect.y + chip_rect.h * 0.5,
                        8.2 * s,
                        if active { GOLD } else { ACCENT },
                        chip_eased,
                        self.t + i as f32 * 0.5,
                        reduce_motion || !active,
                        ui_alpha,
                        ui_add,
                    );
                }
            }
        }

        // Show detail only when a modifier is highlighted or active.
        let info_txt = if let Some(idx) = self.hovered_mutator.or(self.focused_mutator) {
            let m = &MUTATORS[idx];
            format!("{}  ·  {}", format_score_mult(m.score_mult), m.description)
        } else if !selected_mutators.is_empty() {
            format!("Score {}", format_score_mult(mult))
        } else {
            return;
        };
        let info_px = pt_px(10.5, s, 8.5);
        let fit_info = fonts.fit_text(
            FontId::Regular,
            info_px,
            &info_txt,
            (w - 40.0 * s).max(200.0),
        );
        ui_text.draw(
            fit_info,
            FontId::Regular,
            info_px,
            l.cx,
            l.mut_y - 16.0 * s,
            AlignX::Center,
            AlignY::Center,
            if self.hovered_mutator.is_some() || !selected_mutators.is_empty() {
                mix_rgb(GOLD, TEXT, 0.35)
            } else {
                MUTED
            },
            235,
            true,
        );
    }
}

fn menu_button_progress(intro_t: f32, index: usize, reduce_motion: bool) -> f32 {
    if reduce_motion {
        1.0
    } else {
        ((intro_t - index as f32 * 0.055) / 0.34).clamp(0.0, 1.0)
    }
}

fn menu_mutator_progress(intro_t: f32, index: usize, reduce_motion: bool) -> f32 {
    if reduce_motion {
        1.0
    } else {
        ((intro_t - 0.22 - index as f32 * 0.035) / 0.28).clamp(0.0, 1.0)
    }
}

fn menu_button_entry_rect(
    rect: UiRect,
    scale: f32,
    intro_t: f32,
    index: usize,
    reduce_motion: bool,
) -> UiRect {
    let mut rect = rect;
    let progress = menu_button_progress(intro_t, index, reduce_motion);
    let eased = 1.0 - (1.0 - progress).powi(3);
    rect.y -= (1.0 - eased) * 14.0 * scale;
    rect
}

fn menu_mutator_entry_rect(
    rect: UiRect,
    scale: f32,
    intro_t: f32,
    index: usize,
    reduce_motion: bool,
) -> UiRect {
    let mut rect = rect;
    let progress = menu_mutator_progress(intro_t, index, reduce_motion);
    let eased = 1.0 - (1.0 - progress).powi(3);
    rect.y -= (1.0 - eased) * 6.0 * scale;
    rect
}

struct MenuLayout {
    s: f32,
    cx: f32,
    title_y: f32,
    btn_rects: Vec<UiRect>,
    mut_rects: Vec<UiRect>,
    mut_y: f32,
    spotlight_rect: Option<UiRect>,
}

// ---------------------------------------------------------------------------
// Settings Screen
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliderId {
    ArenaMargin,
    MusicVolume,
    SfxVolume,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SettingsAction {
    None,
    Back,
    Changed {
        resize_window: Option<(u32, u32)>,
        toggle_fullscreen: Option<bool>,
        arena_resized: bool,
    },
}

const DISPLAY_PRESETS: &[Option<(u32, u32)>] = &[
    Some((980, 620)),
    Some((1280, 720)),
    Some((1600, 900)),
    None, // Fullscreen
];

const DIFFICULTIES: &[(&str, &str)] = &[("easy", "Easy"), ("normal", "Normal"), ("hard", "Hard")];
const MAP_TYPES: &[(&str, &str)] = &[
    ("circle", "Circle"),
    ("donut", "Donut"),
    ("cross", "Cross"),
    ("diamond", "Diamond"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsFocus {
    Difficulty,
    ArenaShape,
    DisplayMode,
    AutoFire,
    PlayerVisual,
    GamepadEnabled,
    GamepadVibration,
    GamepadDeadzone,
    ArenaScale,
    MusicVolume,
    SfxVolume,
    Shake,
    AdvancedFx,
    ReducedMotion,
    Colorblind,
    HudPlate,
    Back,
}

const SETTINGS_FOCUS_ORDER: [SettingsFocus; 17] = [
    SettingsFocus::Difficulty,
    SettingsFocus::ArenaShape,
    SettingsFocus::DisplayMode,
    SettingsFocus::AutoFire,
    SettingsFocus::PlayerVisual,
    SettingsFocus::GamepadEnabled,
    SettingsFocus::GamepadVibration,
    SettingsFocus::GamepadDeadzone,
    SettingsFocus::ArenaScale,
    SettingsFocus::MusicVolume,
    SettingsFocus::SfxVolume,
    SettingsFocus::Shake,
    SettingsFocus::AdvancedFx,
    SettingsFocus::ReducedMotion,
    SettingsFocus::Colorblind,
    SettingsFocus::HudPlate,
    SettingsFocus::Back,
];

const SHAKE_LEVELS: &[(&str, &str)] = &[("full", "Full"), ("reduced", "Reduced"), ("off", "Off")];

fn cycle_setting_option(current: &str, options: &[(&str, &str)], step: isize) -> String {
    let index = options
        .iter()
        .position(|(value, _)| *value == current)
        .unwrap_or(0) as isize;
    let next = (index + step).rem_euclid(options.len() as isize) as usize;
    options[next].0.to_string()
}

const GAMEPAD_DEADZONE_STEP: f32 = 0.02;

/// Moves the stick deadzone by whole steps, clamped to the allowed range (keyboard).
fn step_gamepad_deadzone(current: f32, step: isize) -> f32 {
    let base = if current.is_finite() {
        current
    } else {
        GAMEPAD_DEADZONE_MIN
    };
    let next = base + step as f32 * GAMEPAD_DEADZONE_STEP;
    ((next * 100.0).round() / 100.0).clamp(GAMEPAD_DEADZONE_MIN, GAMEPAD_DEADZONE_MAX)
}

/// Advances the stick deadzone one step, wrapping back to the minimum past the maximum (mouse click).
fn cycle_gamepad_deadzone(current: f32) -> f32 {
    if current.is_finite() && current + GAMEPAD_DEADZONE_STEP * 0.5 < GAMEPAD_DEADZONE_MAX {
        step_gamepad_deadzone(current, 1)
    } else {
        GAMEPAD_DEADZONE_MIN
    }
}

fn cycle_touch_deadzone(current: f32) -> f32 {
    let base = if current.is_finite() {
        current
    } else {
        TOUCH_DEADZONE_MIN
    };
    if base + TOUCH_DEADZONE_STEP * 0.5 < TOUCH_DEADZONE_MAX {
        ((base + TOUCH_DEADZONE_STEP) * 100.0).round() / 100.0
    } else {
        TOUCH_DEADZONE_MIN
    }
}

fn cycle_touch_scale(current: f32) -> f32 {
    let base = if current.is_finite() { current } else { 1.0 };
    if base + TOUCH_SCALE_STEP * 0.5 < TOUCH_SCALE_MAX {
        ((base + TOUCH_SCALE_STEP) * 100.0).round() / 100.0
    } else {
        TOUCH_SCALE_MIN
    }
}

fn cycle_touch_opacity(current: f32) -> f32 {
    let base = if current.is_finite() { current } else { 0.8 };
    if base + TOUCH_OPACITY_STEP * 0.5 < TOUCH_OPACITY_MAX {
        ((base + TOUCH_OPACITY_STEP) * 100.0).round() / 100.0
    } else {
        TOUCH_OPACITY_MIN
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    Gameplay,
    Controls,
    Display,
    Audio,
}

const PHONE_SETTINGS_TABS: [(SettingsTab, &str); 4] = [
    (SettingsTab::Gameplay, "Gameplay"),
    (SettingsTab::Controls, "Controls"),
    (SettingsTab::Display, "Display"),
    (SettingsTab::Audio, "Audio"),
];

pub struct SettingsScreen {
    pub settings: UserSettings,
    pub enable_advanced_fx: bool,
    pub use_player_art: bool,
    pub tab: SettingsTab,
    active_slider: Option<SliderId>,
    hovered_pos: [f32; 2],
    has_pointer: bool,
    focus_idx: Option<SettingsFocus>,
    back_btn: ButtonStyle,
    t: f32,
}

impl Default for SettingsScreen {
    fn default() -> Self {
        Self::new(UserSettings::default(), true, true)
    }
}

impl SettingsScreen {
    pub fn new(settings: UserSettings, enable_advanced_fx: bool, use_player_art: bool) -> Self {
        Self {
            settings,
            enable_advanced_fx,
            use_player_art,
            tab: SettingsTab::Gameplay,
            active_slider: None,
            hovered_pos: [0.0, 0.0],
            has_pointer: false,
            focus_idx: Some(SettingsFocus::Difficulty),
            back_btn: ButtonStyle::new("Back to Menu", [85, 110, 150], ACCENT),
            t: 0.0,
        }
    }

    pub fn update(&mut self, dt: f32, view_w: u32, view_h: u32) {
        if !self.settings.reduced_motion {
            self.t += dt;
        }
        let back_rect = if is_compact_phone(view_w, view_h) {
            self.phone_layout(view_w, view_h).back_btn
        } else {
            self.layout(view_w, view_h).back_btn
        };
        let hov = self.has_pointer && back_rect.contains(self.hovered_pos[0], self.hovered_pos[1]);
        self.back_btn
            .update_hover(hov, dt, self.settings.reduced_motion);
    }

    pub fn on_mouse_move(&mut self, x: f32, y: f32, view_w: u32, view_h: u32) -> SettingsAction {
        self.hovered_pos = [x, y];
        self.has_pointer = true;
        if let Some(sid) = self.active_slider {
            return self.set_slider_from_x(sid, x, view_w, view_h);
        }
        SettingsAction::None
    }

    pub fn on_mouse_release(&mut self) {
        self.active_slider = None;
    }

    pub fn is_adjusting(&self) -> bool {
        self.active_slider.is_some()
    }

    fn display_preset_index(&self) -> usize {
        if self.settings.fullscreen {
            return DISPLAY_PRESETS.len() - 1;
        }
        let current = self.settings.display_size.unwrap_or((1280, 720));
        DISPLAY_PRESETS
            .iter()
            .position(|preset| *preset == Some(current))
            .unwrap_or(1)
    }

    fn select_display_preset(&mut self, index: usize) -> SettingsAction {
        match DISPLAY_PRESETS.get(index).copied().flatten() {
            None => {
                self.settings.fullscreen = true;
                SettingsAction::Changed {
                    resize_window: None,
                    toggle_fullscreen: Some(true),
                    arena_resized: true,
                }
            }
            Some((pw, ph)) => {
                self.settings.fullscreen = false;
                self.settings.display_size = Some((pw, ph));
                SettingsAction::Changed {
                    resize_window: Some((pw, ph)),
                    toggle_fullscreen: Some(false),
                    arena_resized: true,
                }
            }
        }
    }

    pub fn on_mouse_press(&mut self, x: f32, y: f32, view_w: u32, view_h: u32) -> SettingsAction {
        self.hovered_pos = [x, y];
        self.has_pointer = true;
        if is_compact_phone(view_w, view_h) {
            return self.on_phone_press(x, y, view_w, view_h);
        }
        let l = self.layout(view_w, view_h);

        if l.back_btn.contains(x, y) {
            self.active_slider = None;
            return SettingsAction::Back;
        }

        for (i, (id, _)) in DIFFICULTIES.iter().enumerate() {
            if l.diff_btns[i].contains(x, y) {
                self.focus_idx = Some(SettingsFocus::Difficulty);
                self.settings.difficulty = (*id).to_string();
                return SettingsAction::Changed {
                    resize_window: None,
                    toggle_fullscreen: None,
                    arena_resized: false,
                };
            }
        }
        for (i, (id, _)) in MAP_TYPES.iter().enumerate() {
            if l.map_btns[i].contains(x, y) {
                self.focus_idx = Some(SettingsFocus::ArenaShape);
                self.settings.map_type = (*id).to_string();
                return SettingsAction::Changed {
                    resize_window: None,
                    toggle_fullscreen: None,
                    arena_resized: false,
                };
            }
        }
        if !cfg!(target_os = "android") {
            for (i, _preset) in DISPLAY_PRESETS.iter().enumerate() {
                if l.disp_btns[i].contains(x, y) {
                    self.focus_idx = Some(SettingsFocus::DisplayMode);
                    return self.select_display_preset(i);
                }
            }
        }
        for (sid, rect) in [
            (SliderId::ArenaMargin, l.arena_slider),
            (SliderId::MusicVolume, l.music_slider),
            (SliderId::SfxVolume, l.sfx_slider),
        ] {
            let hit = UiRect::new(rect.x - 10.0, rect.y - 12.0, rect.w + 20.0, rect.h + 24.0);
            if hit.contains(x, y) {
                self.active_slider = Some(sid);
                self.focus_idx = Some(match sid {
                    SliderId::ArenaMargin => SettingsFocus::ArenaScale,
                    SliderId::MusicVolume => SettingsFocus::MusicVolume,
                    SliderId::SfxVolume => SettingsFocus::SfxVolume,
                });
                return self.set_slider_from_x(sid, x, view_w, view_h);
            }
        }

        if l.btn_shake.contains(x, y) {
            self.focus_idx = Some(SettingsFocus::Shake);
            self.settings.shake_level = match self.settings.shake_level.as_str() {
                "full" => "reduced",
                "reduced" => "off",
                _ => "full",
            }
            .to_string();
            return SettingsAction::Changed {
                resize_window: None,
                toggle_fullscreen: None,
                arena_resized: false,
            };
        }
        if l.btn_fx.contains(x, y) {
            self.focus_idx = Some(SettingsFocus::AdvancedFx);
            self.enable_advanced_fx = !self.enable_advanced_fx;
            return SettingsAction::Changed {
                resize_window: None,
                toggle_fullscreen: None,
                arena_resized: false,
            };
        }
        if l.btn_auto.contains(x, y) {
            self.focus_idx = Some(SettingsFocus::AutoFire);
            self.settings.auto_shoot = !self.settings.auto_shoot;
            return SettingsAction::Changed {
                resize_window: None,
                toggle_fullscreen: None,
                arena_resized: false,
            };
        }
        if l.btn_pod.contains(x, y) {
            self.focus_idx = Some(SettingsFocus::PlayerVisual);
            self.use_player_art = !self.use_player_art;
            return SettingsAction::Changed {
                resize_window: None,
                toggle_fullscreen: None,
                arena_resized: false,
            };
        }
        if cfg!(target_os = "android") {
            if l.btn_gamepad.contains(x, y) {
                self.settings.touch_stick_mode =
                    TouchStickMode::from_setting(&self.settings.touch_stick_mode)
                        .toggled()
                        .as_str()
                        .to_string();
                return Self::settings_changed(false);
            }
            if l.btn_vibration.contains(x, y) {
                self.settings.touch_deadzone = cycle_touch_deadzone(self.settings.touch_deadzone);
                return Self::settings_changed(false);
            }
            if l.btn_deadzone.contains(x, y) {
                self.settings.touch_scale = cycle_touch_scale(self.settings.touch_scale);
                return Self::settings_changed(false);
            }
            if l.btn_touch_hand.contains(x, y) {
                self.settings.touch_handedness =
                    TouchHandedness::from_setting(&self.settings.touch_handedness)
                        .toggled()
                        .as_str()
                        .to_string();
                return Self::settings_changed(false);
            }
            if l.btn_touch_opacity.contains(x, y) {
                self.settings.touch_opacity = cycle_touch_opacity(self.settings.touch_opacity);
                return Self::settings_changed(false);
            }
            if l.btn_touch_haptics.contains(x, y) {
                self.settings.touch_haptics = !self.settings.touch_haptics;
                return Self::settings_changed(false);
            }
        } else {
            if l.btn_gamepad.contains(x, y) {
                self.focus_idx = Some(SettingsFocus::GamepadEnabled);
                self.settings.gamepad_enabled = !self.settings.gamepad_enabled;
                return SettingsAction::Changed {
                    resize_window: None,
                    toggle_fullscreen: None,
                    arena_resized: false,
                };
            }
            if l.btn_vibration.contains(x, y) {
                self.focus_idx = Some(SettingsFocus::GamepadVibration);
                self.settings.gamepad_vibration = !self.settings.gamepad_vibration;
                return SettingsAction::Changed {
                    resize_window: None,
                    toggle_fullscreen: None,
                    arena_resized: false,
                };
            }
            if l.btn_deadzone.contains(x, y) {
                self.focus_idx = Some(SettingsFocus::GamepadDeadzone);
                self.settings.gamepad_deadzone =
                    cycle_gamepad_deadzone(self.settings.gamepad_deadzone);
                return SettingsAction::Changed {
                    resize_window: None,
                    toggle_fullscreen: None,
                    arena_resized: false,
                };
            }
        }
        if l.btn_motion.contains(x, y) {
            self.focus_idx = Some(SettingsFocus::ReducedMotion);
            self.settings.reduced_motion = !self.settings.reduced_motion;
            return SettingsAction::Changed {
                resize_window: None,
                toggle_fullscreen: None,
                arena_resized: false,
            };
        }
        if l.btn_colorblind.contains(x, y) {
            self.focus_idx = Some(SettingsFocus::Colorblind);
            self.settings.colorblind_palette = !self.settings.colorblind_palette;
            return SettingsAction::Changed {
                resize_window: None,
                toggle_fullscreen: None,
                arena_resized: false,
            };
        }
        if l.btn_contrast.contains(x, y) {
            self.focus_idx = Some(SettingsFocus::HudPlate);
            self.settings.high_contrast_hud = !self.settings.high_contrast_hud;
            return SettingsAction::Changed {
                resize_window: None,
                toggle_fullscreen: None,
                arena_resized: false,
            };
        }
        SettingsAction::None
    }

    pub fn on_key_nav(
        &mut self,
        dx: isize,
        dy: isize,
        activate: bool,
        back: bool,
    ) -> SettingsAction {
        if back {
            if self.active_slider.is_some() {
                self.active_slider = None;
                return SettingsAction::None;
            }
            return SettingsAction::Back;
        }
        if let Some(sid) = self.active_slider {
            if dx != 0 {
                return self.adjust_slider_value(sid, dx);
            }
            if activate {
                self.active_slider = None;
                return SettingsAction::None;
            }
            if dy != 0 {
                self.active_slider = None;
            }
        }
        if dy != 0 {
            let cur = self
                .focus_idx
                .and_then(|focus| SETTINGS_FOCUS_ORDER.iter().position(|item| *item == focus))
                .unwrap_or(0) as isize;
            let next = (cur - dy).clamp(0, SETTINGS_FOCUS_ORDER.len() as isize - 1) as usize;
            self.focus_idx = Some(SETTINGS_FOCUS_ORDER[next]);
            return SettingsAction::None;
        }
        if dx == 0 && !activate {
            return SettingsAction::None;
        }
        let focus = self.focus_idx.unwrap_or(SettingsFocus::Difficulty);
        self.focus_idx = Some(focus);
        let step = if dx == 0 { 1 } else { dx.signum() };
        match focus {
            SettingsFocus::Difficulty => {
                self.settings.difficulty =
                    cycle_setting_option(&self.settings.difficulty, DIFFICULTIES, step);
                Self::settings_changed(false)
            }
            SettingsFocus::ArenaShape => {
                self.settings.map_type =
                    cycle_setting_option(&self.settings.map_type, MAP_TYPES, step);
                Self::settings_changed(false)
            }
            SettingsFocus::DisplayMode => {
                let index = (self.display_preset_index() as isize + step)
                    .rem_euclid(DISPLAY_PRESETS.len() as isize)
                    as usize;
                self.select_display_preset(index)
            }
            SettingsFocus::AutoFire => {
                self.settings.auto_shoot = !self.settings.auto_shoot;
                Self::settings_changed(false)
            }
            SettingsFocus::PlayerVisual => {
                self.use_player_art = !self.use_player_art;
                Self::settings_changed(false)
            }
            SettingsFocus::GamepadEnabled => {
                self.settings.gamepad_enabled = !self.settings.gamepad_enabled;
                Self::settings_changed(false)
            }
            SettingsFocus::GamepadVibration => {
                self.settings.gamepad_vibration = !self.settings.gamepad_vibration;
                Self::settings_changed(false)
            }
            SettingsFocus::GamepadDeadzone => {
                self.settings.gamepad_deadzone =
                    step_gamepad_deadzone(self.settings.gamepad_deadzone, step);
                Self::settings_changed(false)
            }
            SettingsFocus::ArenaScale => {
                if dx != 0 {
                    self.adjust_slider_value(SliderId::ArenaMargin, dx)
                } else {
                    self.active_slider = Some(SliderId::ArenaMargin);
                    SettingsAction::None
                }
            }
            SettingsFocus::MusicVolume => {
                if dx != 0 {
                    self.adjust_slider_value(SliderId::MusicVolume, dx)
                } else {
                    self.active_slider = Some(SliderId::MusicVolume);
                    SettingsAction::None
                }
            }
            SettingsFocus::SfxVolume => {
                if dx != 0 {
                    self.adjust_slider_value(SliderId::SfxVolume, dx)
                } else {
                    self.active_slider = Some(SliderId::SfxVolume);
                    SettingsAction::None
                }
            }
            SettingsFocus::Shake => {
                self.settings.shake_level =
                    cycle_setting_option(&self.settings.shake_level, SHAKE_LEVELS, step);
                Self::settings_changed(false)
            }
            SettingsFocus::AdvancedFx => {
                self.enable_advanced_fx = !self.enable_advanced_fx;
                Self::settings_changed(false)
            }
            SettingsFocus::ReducedMotion => {
                self.settings.reduced_motion = !self.settings.reduced_motion;
                Self::settings_changed(false)
            }
            SettingsFocus::Colorblind => {
                self.settings.colorblind_palette = !self.settings.colorblind_palette;
                Self::settings_changed(false)
            }
            SettingsFocus::HudPlate => {
                self.settings.high_contrast_hud = !self.settings.high_contrast_hud;
                Self::settings_changed(false)
            }
            SettingsFocus::Back if activate => SettingsAction::Back,
            SettingsFocus::Back => SettingsAction::None,
        }
    }

    fn settings_changed(arena_resized: bool) -> SettingsAction {
        SettingsAction::Changed {
            resize_window: None,
            toggle_fullscreen: None,
            arena_resized,
        }
    }

    fn adjust_slider_value(&mut self, sid: SliderId, direction: isize) -> SettingsAction {
        let step = direction as f32;
        match sid {
            SliderId::ArenaMargin => {
                self.settings.arena_margin = (self.settings.arena_margin + step * 0.01)
                    .clamp(ARENA_MARGIN_MIN, ARENA_MARGIN_MAX);
            }
            SliderId::MusicVolume => {
                self.settings.music_volume =
                    (self.settings.music_volume + step * 0.05).clamp(0.0, 1.0);
            }
            SliderId::SfxVolume => {
                self.settings.sfx_volume = (self.settings.sfx_volume + step * 0.05).clamp(0.0, 1.0);
            }
        }
        Self::settings_changed(sid == SliderId::ArenaMargin)
    }

    fn focused_rect(&self, layout: &SettingsLayout) -> Option<UiRect> {
        let focus = self.focus_idx?;
        let selected = |options: &[(&str, &str)], value: &str| {
            options.iter().position(|(id, _)| *id == value).unwrap_or(0)
        };
        Some(match focus {
            SettingsFocus::Difficulty => {
                layout.diff_btns[selected(DIFFICULTIES, &self.settings.difficulty)]
            }
            SettingsFocus::ArenaShape => {
                layout.map_btns[selected(MAP_TYPES, &self.settings.map_type)]
            }
            SettingsFocus::DisplayMode => layout.disp_btns[self.display_preset_index()],
            SettingsFocus::AutoFire => layout.btn_auto,
            SettingsFocus::PlayerVisual => layout.btn_pod,
            SettingsFocus::GamepadEnabled => layout.btn_gamepad,
            SettingsFocus::GamepadVibration => layout.btn_vibration,
            SettingsFocus::GamepadDeadzone => layout.btn_deadzone,
            SettingsFocus::ArenaScale => layout.arena_slider,
            SettingsFocus::MusicVolume => layout.music_slider,
            SettingsFocus::SfxVolume => layout.sfx_slider,
            SettingsFocus::Shake => layout.btn_shake,
            SettingsFocus::AdvancedFx => layout.btn_fx,
            SettingsFocus::ReducedMotion => layout.btn_motion,
            SettingsFocus::Colorblind => layout.btn_colorblind,
            SettingsFocus::HudPlate => layout.btn_contrast,
            SettingsFocus::Back => layout.back_btn,
        })
    }

    fn set_slider_from_x(
        &mut self,
        sid: SliderId,
        x: f32,
        view_w: u32,
        view_h: u32,
    ) -> SettingsAction {
        let rect = if is_compact_phone(view_w, view_h) {
            let p = self.phone_layout(view_w, view_h);
            match sid {
                SliderId::ArenaMargin => p.arena_slider,
                SliderId::MusicVolume => p.music_slider,
                SliderId::SfxVolume => p.sfx_slider,
            }
        } else {
            let l = self.layout(view_w, view_h);
            match sid {
                SliderId::ArenaMargin => l.arena_slider,
                SliderId::MusicVolume => l.music_slider,
                SliderId::SfxVolume => l.sfx_slider,
            }
        };
        let t = ((x - rect.x) / rect.w.max(1.0)).clamp(0.0, 1.0);
        match sid {
            SliderId::ArenaMargin => {
                self.settings.arena_margin = (ARENA_MARGIN_MIN
                    + t * (ARENA_MARGIN_MAX - ARENA_MARGIN_MIN))
                    .clamp(ARENA_MARGIN_MIN, ARENA_MARGIN_MAX);
            }
            SliderId::MusicVolume => {
                self.settings.music_volume = t;
            }
            SliderId::SfxVolume => {
                self.settings.sfx_volume = t;
            }
        }
        SettingsAction::Changed {
            resize_window: None,
            toggle_fullscreen: None,
            arena_resized: sid == SliderId::ArenaMargin,
        }
    }

    fn layout(&self, view_w: u32, view_h: u32) -> SettingsLayout {
        let safe = ui_safe_rect(view_w, view_h);
        let w = safe.w;
        let h = safe.h;
        let s = ui_scale_cap(ui_scale(view_w, view_h), 1.30)
            .min(h / 600.0)
            .min(w / 780.0);
        let cx = safe.x + w * 0.5;
        let panel_w = (w * 0.94).min(1040.0 * s);
        let panel_h = (h - 32.0 * s).min(640.0 * s);
        let panel_x = cx - panel_w * 0.5;
        let panel_y = safe.y + (h - panel_h) * 0.5;
        let panel = UiRect::new(panel_x, panel_y, panel_w, panel_h);

        let pad = 24.0 * s;
        let col_gap = 28.0 * s;
        let col_w = (panel_w - 2.0 * pad - col_gap) * 0.5;
        let left_x = panel_x + pad;
        let right_x = left_x + col_w + col_gap;
        let top_y = panel_y + panel_h - 115.0 * s;

        let chip_h = 34.0 * s;
        let chip_gap = 8.0 * s;

        // Keep the section headings above the controls, clear of the focus outline.
        let chip_offset = 53.0 * s;
        // Left col rows: Difficulty (y0), Arena Shape (y1), Display Mode (y2), Gameplay (y3)
        let row_step = if ui_logical_dimensions(view_w, view_h).1 < 620.0 {
            76.0 * s
        } else {
            84.0 * s
        };
        let diff_w = (col_w - 2.0 * chip_gap) / 3.0;
        let diff_btns: Vec<UiRect> = (0..3)
            .map(|i| {
                UiRect::new(
                    left_x + (i as f32) * (diff_w + chip_gap),
                    top_y - chip_offset,
                    diff_w,
                    chip_h,
                )
            })
            .collect();

        let y1 = top_y - row_step;
        let map_w = (col_w - 3.0 * chip_gap) / 4.0;
        let map_btns: Vec<UiRect> = (0..4)
            .map(|i| {
                UiRect::new(
                    left_x + (i as f32) * (map_w + chip_gap),
                    y1 - chip_offset,
                    map_w,
                    chip_h,
                )
            })
            .collect();

        let y2 = y1 - row_step;
        let disp_w = (col_w - 3.0 * chip_gap) / 4.0;
        let disp_btns: Vec<UiRect> = (0..4)
            .map(|i| {
                UiRect::new(
                    left_x + (i as f32) * (disp_w + chip_gap),
                    y2 - chip_offset,
                    disp_w,
                    chip_h,
                )
            })
            .collect();

        let y3 = if cfg!(target_os = "android") {
            y2
        } else {
            y2 - row_step
        };
        let half_w = (col_w - chip_gap) * 0.5;
        let btn_auto = UiRect::new(left_x, y3 - chip_offset, half_w, chip_h);
        let btn_pod = UiRect::new(left_x + half_w + chip_gap, y3 - chip_offset, half_w, chip_h);

        // Left col, row 4 (+ row 5 on Android tablets): controller / touch options
        let y4 = y3 - row_step;
        let pad_w = (col_w - 2.0 * chip_gap) / 3.0;
        let btn_gamepad = UiRect::new(left_x, y4 - chip_offset, pad_w, chip_h);
        let btn_vibration = UiRect::new(left_x + pad_w + chip_gap, y4 - chip_offset, pad_w, chip_h);
        let btn_deadzone = UiRect::new(
            left_x + 2.0 * (pad_w + chip_gap),
            y4 - chip_offset,
            pad_w,
            chip_h,
        );
        let y5 = y4 - chip_h - 10.0 * s;
        let btn_touch_hand = UiRect::new(left_x, y5 - chip_offset, pad_w, chip_h);
        let btn_touch_opacity =
            UiRect::new(left_x + pad_w + chip_gap, y5 - chip_offset, pad_w, chip_h);
        let btn_touch_haptics = UiRect::new(
            left_x + 2.0 * (pad_w + chip_gap),
            y5 - chip_offset,
            pad_w,
            chip_h,
        );

        // Right col: Arena Slider, Music Slider, SFX Slider, Visual/FX row, Accessibility row
        let slider_h = 10.0 * s;
        let arena_slider = UiRect::new(right_x, top_y - 28.0 * s, col_w, slider_h);
        let music_slider = UiRect::new(right_x, top_y - 98.0 * s, col_w, slider_h);
        let sfx_slider = UiRect::new(right_x, top_y - 168.0 * s, col_w, slider_h);

        let r_fx_y = top_y - 246.0 * s;
        let btn_shake = UiRect::new(right_x, r_fx_y - chip_offset, half_w, chip_h);
        let btn_fx = UiRect::new(
            right_x + half_w + chip_gap,
            r_fx_y - chip_offset,
            half_w,
            chip_h,
        );

        let r_acc_y = r_fx_y - 84.0 * s;
        let acc_w = (col_w - 2.0 * chip_gap) / 3.0;
        let btn_motion = UiRect::new(right_x, r_acc_y - chip_offset, acc_w, chip_h);
        let btn_colorblind = UiRect::new(
            right_x + acc_w + chip_gap,
            r_acc_y - chip_offset,
            acc_w,
            chip_h,
        );
        let btn_contrast = UiRect::new(
            right_x + 2.0 * (acc_w + chip_gap),
            r_acc_y - chip_offset,
            acc_w,
            chip_h,
        );

        let bw = 180.0 * s;
        let bh = 42.0 * s;
        let back_btn = UiRect::new(cx - bw * 0.5, panel_y + 16.0 * s, bw, bh);

        SettingsLayout {
            s,
            panel,
            left_x,
            right_x,
            top_y,
            y1,
            y2,
            y3,
            y4,
            r_fx_y,
            r_acc_y,
            diff_btns,
            map_btns,
            disp_btns,
            btn_auto,
            btn_pod,
            btn_gamepad,
            btn_vibration,
            btn_deadzone,
            btn_touch_hand,
            btn_touch_opacity,
            btn_touch_haptics,
            arena_slider,
            music_slider,
            sfx_slider,
            btn_shake,
            btn_fx,
            btn_motion,
            btn_colorblind,
            btn_contrast,
            back_btn,
        }
    }

    fn phone_layout(&self, view_w: u32, view_h: u32) -> PhoneSettingsLayout {
        let safe = ui_safe_rect(view_w, view_h);
        let d = ui_density();
        let hs = ((safe.h / d) / 360.0).clamp(0.80, 1.12) * d;
        let panel = UiRect::new(
            safe.x + 2.0 * d,
            safe.y + 4.0 * d,
            (safe.w - 4.0 * d).max(200.0 * d),
            (safe.h - 8.0 * d).max(180.0 * d),
        );
        let pad = 12.0 * hs;
        let header_h = 44.0 * hs;
        let header_y = panel.y + panel.h - header_h;
        let back_btn = UiRect::new(
            panel.x + pad,
            header_y + (header_h - 36.0 * hs) * 0.5,
            88.0 * hs,
            36.0 * hs,
        );

        let content_top = header_y - 8.0 * hs;
        let content_bottom = panel.y + pad;
        let content_h = (content_top - content_bottom).max(120.0 * d);
        let tab_w = (116.0 * hs).min(panel.w * 0.28);
        let tab_gap = 7.0 * hs;
        let tab_h = ((content_h - tab_gap * 3.0) / 4.0).clamp(32.0 * d, 52.0 * d);
        let tab_x = panel.x + pad;
        let tabs: [UiRect; 4] = std::array::from_fn(|i| {
            UiRect::new(
                tab_x,
                content_top - (i as f32 + 1.0) * tab_h - i as f32 * tab_gap,
                tab_w,
                tab_h,
            )
        });

        let body_x = tab_x + tab_w + 14.0 * hs;
        let body_w = (panel.x + panel.w - pad - body_x).max(160.0 * d);
        let gap = 7.0 * hs;
        let row_h = ((content_h - 22.0 * hs) / 4.0).clamp(36.0 * d, 56.0 * d);
        let chip_h = (row_h * 0.64).clamp(28.0 * d, 38.0 * d);
        let row_y = |idx: usize| content_top - (idx as f32) * row_h - 20.0 * hs - chip_h;

        let make_row = |idx: usize, count: usize| -> Vec<UiRect> {
            let y = row_y(idx);
            let w = (body_w - gap * (count.saturating_sub(1) as f32)) / count.max(1) as f32;
            (0..count)
                .map(|i| UiRect::new(body_x + i as f32 * (w + gap), y, w, chip_h))
                .collect()
        };

        let diff_btns = make_row(0, 3);
        let map_btns = make_row(1, 4);
        let gameplay_toggles = make_row(2, 2);
        let slider_h = 12.0 * hs;
        let arena_slider = UiRect::new(
            body_x,
            row_y(3) + (chip_h - slider_h) * 0.5,
            body_w,
            slider_h,
        );

        let controls_row0 = make_row(0, 2);
        let controls_row1 = make_row(1, 2);
        let controls_row2 = make_row(2, 2);

        let display_row0 = make_row(0, 2);
        let display_row1 = make_row(1, 3);

        let music_slider = UiRect::new(
            body_x,
            row_y(0) + (chip_h - slider_h) * 0.5,
            body_w,
            slider_h,
        );
        let sfx_slider = UiRect::new(
            body_x,
            row_y(1) + (chip_h - slider_h) * 0.5,
            body_w,
            slider_h,
        );

        PhoneSettingsLayout {
            s: hs,
            d,
            panel,
            header_y,
            header_h,
            back_btn,
            tabs,
            body_x,
            diff_btns,
            map_btns,
            btn_auto: gameplay_toggles[0],
            btn_pod: gameplay_toggles[1],
            arena_slider,
            btn_stick_mode: controls_row0[0],
            btn_handedness: controls_row0[1],
            btn_deadzone: controls_row1[0],
            btn_haptics: controls_row1[1],
            btn_scale: controls_row2[0],
            btn_opacity: controls_row2[1],
            btn_shake: display_row0[0],
            btn_fx: display_row0[1],
            btn_motion: display_row1[0],
            btn_colorblind: display_row1[1],
            btn_contrast: display_row1[2],
            music_slider,
            sfx_slider,
            content_top,
            row_h,
        }
    }

    fn on_phone_press(&mut self, x: f32, y: f32, view_w: u32, view_h: u32) -> SettingsAction {
        let p = self.phone_layout(view_w, view_h);
        if p.back_btn.contains(x, y) {
            self.active_slider = None;
            return SettingsAction::Back;
        }
        for (i, (tab, _)) in PHONE_SETTINGS_TABS.iter().enumerate() {
            if p.tabs[i].contains(x, y) {
                self.tab = *tab;
                self.active_slider = None;
                return SettingsAction::None;
            }
        }
        match self.tab {
            SettingsTab::Gameplay => {
                for (i, (id, _)) in DIFFICULTIES.iter().enumerate() {
                    if p.diff_btns[i].contains(x, y) {
                        self.settings.difficulty = (*id).to_string();
                        return Self::settings_changed(false);
                    }
                }
                for (i, (id, _)) in MAP_TYPES.iter().enumerate() {
                    if p.map_btns[i].contains(x, y) {
                        self.settings.map_type = (*id).to_string();
                        return Self::settings_changed(false);
                    }
                }
                if p.btn_auto.contains(x, y) {
                    self.settings.auto_shoot = !self.settings.auto_shoot;
                    return Self::settings_changed(false);
                }
                if p.btn_pod.contains(x, y) {
                    self.use_player_art = !self.use_player_art;
                    return Self::settings_changed(false);
                }
                let hit = UiRect::new(
                    p.arena_slider.x - 10.0 * p.d,
                    p.arena_slider.y - 16.0 * p.d,
                    p.arena_slider.w + 20.0 * p.d,
                    p.arena_slider.h + 32.0 * p.d,
                );
                if hit.contains(x, y) {
                    self.active_slider = Some(SliderId::ArenaMargin);
                    return self.set_slider_from_x(SliderId::ArenaMargin, x, view_w, view_h);
                }
            }
            SettingsTab::Controls => {
                if p.btn_stick_mode.contains(x, y) {
                    self.settings.touch_stick_mode =
                        TouchStickMode::from_setting(&self.settings.touch_stick_mode)
                            .toggled()
                            .as_str()
                            .to_string();
                    return Self::settings_changed(false);
                }
                if p.btn_handedness.contains(x, y) {
                    self.settings.touch_handedness =
                        TouchHandedness::from_setting(&self.settings.touch_handedness)
                            .toggled()
                            .as_str()
                            .to_string();
                    return Self::settings_changed(false);
                }
                if p.btn_deadzone.contains(x, y) {
                    self.settings.touch_deadzone =
                        cycle_touch_deadzone(self.settings.touch_deadzone);
                    return Self::settings_changed(false);
                }
                if p.btn_haptics.contains(x, y) {
                    self.settings.touch_haptics = !self.settings.touch_haptics;
                    return Self::settings_changed(false);
                }
                if p.btn_scale.contains(x, y) {
                    self.settings.touch_scale = cycle_touch_scale(self.settings.touch_scale);
                    return Self::settings_changed(false);
                }
                if p.btn_opacity.contains(x, y) {
                    self.settings.touch_opacity = cycle_touch_opacity(self.settings.touch_opacity);
                    return Self::settings_changed(false);
                }
            }
            SettingsTab::Display => {
                if p.btn_shake.contains(x, y) {
                    self.settings.shake_level = match self.settings.shake_level.as_str() {
                        "full" => "reduced",
                        "reduced" => "off",
                        _ => "full",
                    }
                    .to_string();
                    return Self::settings_changed(false);
                }
                if p.btn_fx.contains(x, y) {
                    self.enable_advanced_fx = !self.enable_advanced_fx;
                    return Self::settings_changed(false);
                }
                if p.btn_motion.contains(x, y) {
                    self.settings.reduced_motion = !self.settings.reduced_motion;
                    return Self::settings_changed(false);
                }
                if p.btn_colorblind.contains(x, y) {
                    self.settings.colorblind_palette = !self.settings.colorblind_palette;
                    return Self::settings_changed(false);
                }
                if p.btn_contrast.contains(x, y) {
                    self.settings.high_contrast_hud = !self.settings.high_contrast_hud;
                    return Self::settings_changed(false);
                }
            }
            SettingsTab::Audio => {
                for (sid, rect) in [
                    (SliderId::MusicVolume, p.music_slider),
                    (SliderId::SfxVolume, p.sfx_slider),
                ] {
                    let hit = UiRect::new(
                        rect.x - 10.0 * p.d,
                        rect.y - 16.0 * p.d,
                        rect.w + 20.0 * p.d,
                        rect.h + 32.0 * p.d,
                    );
                    if hit.contains(x, y) {
                        self.active_slider = Some(sid);
                        return self.set_slider_from_x(sid, x, view_w, view_h);
                    }
                }
            }
        }
        SettingsAction::None
    }

    fn draw_phone(
        &self,
        ui_alpha: &mut SdfBatch,
        ui_add: &mut SdfBatch,
        ui_text: &mut TextBatch,
        view_w: u32,
        view_h: u32,
    ) {
        let p = self.phone_layout(view_w, view_h);
        let s = p.s;
        let d = p.d;
        let [mx, my] = self.hovered_pos;
        ui_alpha.panel(
            0.0,
            0.0,
            view_w as f32,
            view_h as f32,
            0.0,
            linear_rgba(BACKGROUND, 195, 1.0),
        );
        draw_panel(
            ui_alpha,
            p.panel,
            12.0 * s,
            1.4 * d,
            PANEL,
            238,
            ACCENT,
            95,
            5.0 * s,
        );

        let mut back = self.back_btn.clone();
        back.label = "Back".to_string();
        draw_button(ui_alpha, ui_text, p.back_btn, &back, 11.5 * d, s);
        draw_icon(
            IconId::NavBack,
            p.back_btn.x + 15.0 * s,
            p.back_btn.y + p.back_btn.h * 0.5,
            7.0 * s,
            ACCENT,
            1.0,
            self.t,
            self.settings.reduced_motion,
            ui_alpha,
            ui_add,
        );
        let head_y = p.header_y + p.header_h * 0.5;
        ui_text.draw_hdr(
            "SETTINGS",
            FontId::Head,
            18.0 * d,
            p.back_btn.x + p.back_btn.w + 14.0 * s,
            head_y,
            AlignX::Left,
            AlignY::Center,
            TEXT,
            1.0,
            true,
        );
        ui_text.draw(
            format!(
                "v{} · Rules {}",
                env!("CARGO_PKG_VERSION"),
                crate::sim::replay::SIMULATION_RULES_VERSION
            ),
            FontId::Regular,
            9.5 * d,
            p.panel.x + p.panel.w - 14.0 * s,
            head_y,
            AlignX::Right,
            AlignY::Center,
            MUTED,
            225,
            false,
        );
        ui_alpha.line(
            p.panel.x + 10.0 * s,
            p.header_y,
            p.panel.x + p.panel.w - 10.0 * s,
            p.header_y,
            d,
            linear_rgba(ACCENT, 60, 1.0),
        );

        // Left tab rail
        let tab_px = 10.8 * d;
        for (i, (tab, label)) in PHONE_SETTINGS_TABS.iter().enumerate() {
            draw_chip(
                ui_alpha,
                ui_text,
                p.tabs[i],
                label,
                self.tab == *tab,
                self.has_pointer && p.tabs[i].contains(mx, my),
                ACCENT,
                tab_px,
                s,
                1.0,
            );
        }
        let divider_x = p.body_x - 7.0 * s;
        ui_alpha.line(
            divider_x,
            p.panel.y + 10.0 * s,
            divider_x,
            p.header_y - 6.0 * s,
            d,
            linear_rgba(ACCENT, 55, 1.0),
        );

        let sec_px = 11.2 * d;
        let chip_px = 10.0 * d;
        let draw_sec = |txt: &mut TextBatch, idx: usize, title: &str| {
            txt.draw(
                title,
                FontId::Bold,
                sec_px,
                p.body_x,
                p.content_top - (idx as f32) * p.row_h - 10.0 * hs_fallback(p.s),
                AlignX::Left,
                AlignY::Center,
                TEXT,
                250,
                true,
            );
        };

        match self.tab {
            SettingsTab::Gameplay => {
                draw_sec(ui_text, 0, "Difficulty");
                for (i, (id, label)) in DIFFICULTIES.iter().enumerate() {
                    let active = self.settings.difficulty == *id;
                    let col = if *id == "hard" {
                        [225, 95, 110]
                    } else if *id == "easy" {
                        SUCCESS
                    } else {
                        ACCENT
                    };
                    draw_chip(
                        ui_alpha,
                        ui_text,
                        p.diff_btns[i],
                        label,
                        active,
                        self.has_pointer && p.diff_btns[i].contains(mx, my),
                        col,
                        chip_px,
                        s,
                        1.0,
                    );
                }
                draw_sec(ui_text, 1, "Arena Shape");
                for (i, (id, label)) in MAP_TYPES.iter().enumerate() {
                    draw_chip(
                        ui_alpha,
                        ui_text,
                        p.map_btns[i],
                        label,
                        self.settings.map_type == *id,
                        self.has_pointer && p.map_btns[i].contains(mx, my),
                        ACCENT,
                        chip_px,
                        s,
                        1.0,
                    );
                }
                draw_sec(ui_text, 2, "Gameplay & Style");
                draw_chip(
                    ui_alpha,
                    ui_text,
                    p.btn_auto,
                    if self.settings.auto_shoot {
                        "Auto-Fire: ON"
                    } else {
                        "Auto-Fire: OFF"
                    },
                    self.settings.auto_shoot,
                    self.has_pointer && p.btn_auto.contains(mx, my),
                    SUCCESS,
                    chip_px,
                    s,
                    1.0,
                );
                draw_chip(
                    ui_alpha,
                    ui_text,
                    p.btn_pod,
                    if self.use_player_art {
                        "Visual: Pod Rig"
                    } else {
                        "Visual: Classic"
                    },
                    self.use_player_art,
                    self.has_pointer && p.btn_pod.contains(mx, my),
                    ACCENT,
                    chip_px,
                    s,
                    1.0,
                );
                let arena_pct = (self.settings.arena_margin * 100.0).round() as i32;
                draw_sec(ui_text, 3, &format!("Arena Scale: {arena_pct}%"));
                let arena_frac = ((self.settings.arena_margin - ARENA_MARGIN_MIN)
                    / (ARENA_MARGIN_MAX - ARENA_MARGIN_MIN))
                    .clamp(0.0, 1.0);
                draw_slider(
                    ui_alpha,
                    p.arena_slider,
                    arena_frac,
                    ACCENT,
                    self.has_pointer && p.arena_slider.contains(mx, my),
                    self.active_slider == Some(SliderId::ArenaMargin),
                    false,
                    s,
                );
            }
            SettingsTab::Controls => {
                let mode = TouchStickMode::from_setting(&self.settings.touch_stick_mode);
                let hand = TouchHandedness::from_setting(&self.settings.touch_handedness);
                let dz_pct = (self.settings.touch_deadzone * 100.0).round() as i32;
                let size_pct = (self.settings.touch_scale * 100.0).round() as i32;
                let opacity_pct = (self.settings.touch_opacity * 100.0).round() as i32;

                draw_sec(ui_text, 0, "Stick Mode & Layout");
                draw_chip(
                    ui_alpha,
                    ui_text,
                    p.btn_stick_mode,
                    &format!("Stick: {}", mode.label()),
                    mode == TouchStickMode::Dynamic,
                    self.has_pointer && p.btn_stick_mode.contains(mx, my),
                    ACCENT,
                    chip_px,
                    s,
                    1.0,
                );
                draw_chip(
                    ui_alpha,
                    ui_text,
                    p.btn_handedness,
                    hand.label(),
                    hand == TouchHandedness::Left,
                    self.has_pointer && p.btn_handedness.contains(mx, my),
                    ACCENT,
                    chip_px,
                    s,
                    1.0,
                );

                draw_sec(ui_text, 1, "Precision & Haptics");
                draw_chip(
                    ui_alpha,
                    ui_text,
                    p.btn_deadzone,
                    &format!("Deadzone: {dz_pct}%"),
                    false,
                    self.has_pointer && p.btn_deadzone.contains(mx, my),
                    GOLD,
                    chip_px,
                    s,
                    1.0,
                );
                draw_chip(
                    ui_alpha,
                    ui_text,
                    p.btn_haptics,
                    if self.settings.touch_haptics {
                        "Haptics: ON"
                    } else {
                        "Haptics: OFF"
                    },
                    self.settings.touch_haptics,
                    self.has_pointer && p.btn_haptics.contains(mx, my),
                    SUCCESS,
                    chip_px,
                    s,
                    1.0,
                );

                draw_sec(ui_text, 2, "Size & Opacity");
                draw_chip(
                    ui_alpha,
                    ui_text,
                    p.btn_scale,
                    &format!("Control Size: {size_pct}%"),
                    false,
                    self.has_pointer && p.btn_scale.contains(mx, my),
                    SUCCESS,
                    chip_px,
                    s,
                    1.0,
                );
                draw_chip(
                    ui_alpha,
                    ui_text,
                    p.btn_opacity,
                    &format!("Opacity: {opacity_pct}%"),
                    false,
                    self.has_pointer && p.btn_opacity.contains(mx, my),
                    GOLD,
                    chip_px,
                    s,
                    1.0,
                );

                ui_text.draw(
                    "Dynamic follows thumb past rim · Left-Handed mirrors sticks & actions",
                    FontId::Regular,
                    9.2 * d,
                    p.body_x,
                    p.panel.y + 20.0 * s,
                    AlignX::Left,
                    AlignY::Center,
                    MUTED,
                    225,
                    false,
                );
            }
            SettingsTab::Display => {
                draw_sec(ui_text, 0, "Feedback & Effects");
                let shake_lbl = match self.settings.shake_level.as_str() {
                    "reduced" => "Shake: Reduced",
                    "off" => "Shake: Off",
                    _ => "Shake: Full",
                };
                draw_chip(
                    ui_alpha,
                    ui_text,
                    p.btn_shake,
                    shake_lbl,
                    self.settings.shake_level == "full",
                    self.has_pointer && p.btn_shake.contains(mx, my),
                    ACCENT,
                    chip_px,
                    s,
                    1.0,
                );
                draw_chip(
                    ui_alpha,
                    ui_text,
                    p.btn_fx,
                    if self.enable_advanced_fx {
                        "Advanced FX: ON"
                    } else {
                        "Advanced FX: OFF"
                    },
                    self.enable_advanced_fx,
                    self.has_pointer && p.btn_fx.contains(mx, my),
                    SUCCESS,
                    chip_px,
                    s,
                    1.0,
                );
                draw_sec(ui_text, 1, "Accessibility");
                draw_chip(
                    ui_alpha,
                    ui_text,
                    p.btn_motion,
                    if self.settings.reduced_motion {
                        "Motion: Low"
                    } else {
                        "Motion: Full"
                    },
                    self.settings.reduced_motion,
                    self.has_pointer && p.btn_motion.contains(mx, my),
                    GOLD,
                    chip_px,
                    s,
                    1.0,
                );
                draw_chip(
                    ui_alpha,
                    ui_text,
                    p.btn_colorblind,
                    if self.settings.colorblind_palette {
                        "Colorblind: ON"
                    } else {
                        "Colorblind: OFF"
                    },
                    self.settings.colorblind_palette,
                    self.has_pointer && p.btn_colorblind.contains(mx, my),
                    GOLD,
                    chip_px,
                    s,
                    1.0,
                );
                draw_chip(
                    ui_alpha,
                    ui_text,
                    p.btn_contrast,
                    if self.settings.high_contrast_hud {
                        "HUD Plate: ON"
                    } else {
                        "HUD Plate: OFF"
                    },
                    self.settings.high_contrast_hud,
                    self.has_pointer && p.btn_contrast.contains(mx, my),
                    GOLD,
                    chip_px,
                    s,
                    1.0,
                );
            }
            SettingsTab::Audio => {
                let mus_pct = (self.settings.music_volume * 100.0).round() as i32;
                let sfx_pct = (self.settings.sfx_volume * 100.0).round() as i32;
                draw_sec(ui_text, 0, &format!("Music Volume: {mus_pct}%"));
                draw_slider(
                    ui_alpha,
                    p.music_slider,
                    self.settings.music_volume,
                    ACCENT,
                    self.has_pointer && p.music_slider.contains(mx, my),
                    self.active_slider == Some(SliderId::MusicVolume),
                    false,
                    s,
                );
                draw_sec(ui_text, 1, &format!("SFX Volume: {sfx_pct}%"));
                draw_slider(
                    ui_alpha,
                    p.sfx_slider,
                    self.settings.sfx_volume,
                    ACCENT,
                    self.has_pointer && p.sfx_slider.contains(mx, my),
                    self.active_slider == Some(SliderId::SfxVolume),
                    false,
                    s,
                );
                ui_text.draw(
                    "Audio pauses automatically when PLOUTO goes to the background",
                    FontId::Regular,
                    9.2 * d,
                    p.body_x,
                    p.panel.y + 20.0 * s,
                    AlignX::Left,
                    AlignY::Center,
                    MUTED,
                    225,
                    false,
                );
            }
        }
    }

    pub fn draw(
        &self,
        ui_alpha: &mut SdfBatch,
        ui_add: &mut SdfBatch,
        ui_text: &mut TextBatch,
        view_w: u32,
        view_h: u32,
    ) {
        if is_compact_phone(view_w, view_h) {
            self.draw_phone(ui_alpha, ui_add, ui_text, view_w, view_h);
            return;
        }
        let l = self.layout(view_w, view_h);
        let s = l.s;
        let w = view_w as f32;
        let h = view_h as f32;
        let [mx, my] = self.hovered_pos;

        ui_alpha.panel(0.0, 0.0, w, h, 0.0, linear_rgba(BACKGROUND, 195, 1.0));
        draw_panel(
            ui_alpha,
            l.panel,
            16.0 * s,
            1.5 * s,
            PANEL,
            238,
            ACCENT,
            95,
            6.0 * s,
        );
        let panel_top = l.panel.y + l.panel.h;
        let header_x = l.left_x;
        let right_edge = l.panel.x + l.panel.w - (l.left_x - l.panel.x);
        ui_text.draw_hdr(
            "SETTINGS",
            FontId::Head,
            31.0 * s,
            header_x,
            panel_top - 33.0 * s,
            AlignX::Left,
            AlignY::Center,
            TEXT,
            1.0,
            true,
        );
        ui_text.draw(
            format!(
                "v{}  ·  Rules {}",
                env!("CARGO_PKG_VERSION"),
                crate::sim::replay::SIMULATION_RULES_VERSION
            ),
            FontId::Regular,
            13.0 * s,
            right_edge,
            panel_top - 33.0 * s,
            AlignX::Right,
            AlignY::Center,
            MUTED,
            230,
            false,
        );
        ui_text.draw(
            if cfg!(target_os = "android") {
                "Tap a setting or drag the arena scale."
            } else {
                "Arrow keys to navigate  ·  Enter to select  ·  Esc to go back"
            },
            FontId::Regular,
            15.0 * s,
            header_x,
            panel_top - 62.0 * s,
            AlignX::Left,
            AlignY::Center,
            MUTED,
            230,
            true,
        );

        let footer_y = l.back_btn.y + l.back_btn.h + 10.0 * s;
        let divider_y = panel_top - 83.0 * s;
        let rule = linear_rgba(ACCENT, 55, 1.0);
        ui_alpha.line(header_x, divider_y, right_edge, divider_y, s, rule);
        ui_alpha.line(header_x, footer_y, right_edge, footer_y, s, rule);
        ui_alpha.line(
            l.right_x - 14.0 * s,
            footer_y + 8.0 * s,
            l.right_x - 14.0 * s,
            divider_y - 8.0 * s,
            s,
            rule,
        );

        let sec_px = 18.0 * s;
        let chip_px = 14.5 * s;
        let draw_sec = |txt_batch: &mut TextBatch, x: f32, y: f32, title: &str, note: &str| {
            txt_batch.draw(
                title,
                FontId::Bold,
                sec_px,
                x,
                y,
                AlignX::Left,
                AlignY::Center,
                TEXT,
                255,
                true,
            );
            if !note.is_empty() {
                txt_batch.draw(
                    note,
                    FontId::Regular,
                    pt_px(10.0, s, 8.5),
                    x + 125.0 * s,
                    y,
                    AlignX::Left,
                    AlignY::Center,
                    MUTED,
                    210,
                    false,
                );
            }
        };

        // Left column: Difficulty Chevrons & 3D Spinning Arena Shapes!
        draw_sec(
            ui_text,
            l.left_x,
            l.top_y - 6.0 * s,
            "Difficulty",
            "(next run)",
        );
        for (i, (id, label)) in DIFFICULTIES.iter().enumerate() {
            let active = self.settings.difficulty == *id;
            let hov = self.has_pointer && l.diff_btns[i].contains(mx, my);
            draw_chip(
                ui_alpha,
                ui_text,
                l.diff_btns[i],
                label,
                active,
                hov,
                ACCENT,
                chip_px,
                s,
                1.0,
            );
            let dcol = match *id {
                "easy" => SUCCESS,
                "hard" => [200, 70, 90],
                _ => ACCENT,
            };
            draw_icon(
                IconId::from_difficulty(id),
                l.diff_btns[i].x + 15.0 * s,
                l.diff_btns[i].y + l.diff_btns[i].h * 0.5,
                7.5 * s,
                dcol,
                1.0,
                self.t,
                self.settings.reduced_motion,
                ui_alpha,
                ui_add,
            );
        }

        draw_sec(
            ui_text,
            l.left_x,
            l.y1 - 6.0 * s,
            "Arena Shape",
            "(next run)",
        );
        for (i, (id, label)) in MAP_TYPES.iter().enumerate() {
            let active = self.settings.map_type == *id;
            let hov = self.has_pointer && l.map_btns[i].contains(mx, my);
            draw_chip(
                ui_alpha,
                ui_text,
                l.map_btns[i],
                label,
                active,
                hov,
                ACCENT,
                chip_px,
                s,
                1.0,
            );
            draw_icon(
                IconId::from_arena(id),
                l.map_btns[i].x + 16.0 * s,
                l.map_btns[i].y + l.map_btns[i].h * 0.5,
                10.5 * s,
                if active { [100, 220, 255] } else { ACCENT },
                1.0,
                self.t,
                self.settings.reduced_motion || (!active && !hov),
                ui_alpha,
                ui_add,
            );
        }

        if !cfg!(target_os = "android") {
            draw_sec(ui_text, l.left_x, l.y2 - 6.0 * s, "Display Mode", "");
            let disp_labels = ["980x620", "1280x720", "1600x900", "Fullscreen"];
            for (i, preset) in DISPLAY_PRESETS.iter().enumerate() {
                let active = match preset {
                    None => self.settings.fullscreen,
                    Some((pw, ph)) => !self.settings.fullscreen && view_w == *pw && view_h == *ph,
                };
                let hov = self.has_pointer && l.disp_btns[i].contains(mx, my);
                draw_chip(
                    ui_alpha,
                    ui_text,
                    l.disp_btns[i],
                    disp_labels[i],
                    active,
                    hov,
                    ACCENT,
                    chip_px,
                    s,
                    1.0,
                );
            }
        }

        draw_sec(ui_text, l.left_x, l.y3 - 6.0 * s, "Gameplay & Style", "");
        draw_chip(
            ui_alpha,
            ui_text,
            l.btn_auto,
            if self.settings.auto_shoot {
                "Auto-Fire: ON"
            } else {
                "Auto-Fire: OFF"
            },
            self.settings.auto_shoot,
            self.has_pointer && l.btn_auto.contains(mx, my),
            SUCCESS,
            chip_px,
            s,
            1.0,
        );
        draw_chip(
            ui_alpha,
            ui_text,
            l.btn_pod,
            if self.use_player_art {
                "Visual: Pod Rig"
            } else {
                "Visual: Classic"
            },
            self.use_player_art,
            self.has_pointer && l.btn_pod.contains(mx, my),
            ACCENT,
            chip_px,
            s,
            1.0,
        );

        // Controller / touch options
        if cfg!(target_os = "android") {
            draw_sec(ui_text, l.left_x, l.y4 - 6.0 * s, "Touch Controls", "");
            let mode = TouchStickMode::from_setting(&self.settings.touch_stick_mode);
            let mode_lbl = format!("Stick: {}", mode.label());
            let dz_pct = (self.settings.touch_deadzone * 100.0).round() as i32;
            let dz_lbl = format!("Deadzone: {dz_pct}%");
            let size_pct = (self.settings.touch_scale * 100.0).round() as i32;
            let size_lbl = format!("Size: {size_pct}%");
            draw_chip(
                ui_alpha,
                ui_text,
                l.btn_gamepad,
                &mode_lbl,
                mode == TouchStickMode::Dynamic,
                self.has_pointer && l.btn_gamepad.contains(mx, my),
                ACCENT,
                chip_px,
                s,
                1.0,
            );
            draw_chip(
                ui_alpha,
                ui_text,
                l.btn_vibration,
                &dz_lbl,
                false,
                self.has_pointer && l.btn_vibration.contains(mx, my),
                GOLD,
                chip_px,
                s,
                1.0,
            );
            draw_chip(
                ui_alpha,
                ui_text,
                l.btn_deadzone,
                &size_lbl,
                false,
                self.has_pointer && l.btn_deadzone.contains(mx, my),
                SUCCESS,
                chip_px,
                s,
                1.0,
            );
            let hand = TouchHandedness::from_setting(&self.settings.touch_handedness);
            let op_pct = (self.settings.touch_opacity * 100.0).round() as i32;
            draw_chip(
                ui_alpha,
                ui_text,
                l.btn_touch_hand,
                hand.label(),
                hand == TouchHandedness::Left,
                self.has_pointer && l.btn_touch_hand.contains(mx, my),
                ACCENT,
                chip_px,
                s,
                1.0,
            );
            draw_chip(
                ui_alpha,
                ui_text,
                l.btn_touch_opacity,
                &format!("Opacity: {op_pct}%"),
                false,
                self.has_pointer && l.btn_touch_opacity.contains(mx, my),
                GOLD,
                chip_px,
                s,
                1.0,
            );
            draw_chip(
                ui_alpha,
                ui_text,
                l.btn_touch_haptics,
                if self.settings.touch_haptics {
                    "Haptics: ON"
                } else {
                    "Haptics: OFF"
                },
                self.settings.touch_haptics,
                self.has_pointer && l.btn_touch_haptics.contains(mx, my),
                SUCCESS,
                chip_px,
                s,
                1.0,
            );
        } else {
            draw_sec(ui_text, l.left_x, l.y4 - 6.0 * s, "Controller", "");
            draw_chip(
                ui_alpha,
                ui_text,
                l.btn_gamepad,
                if self.settings.gamepad_enabled {
                    "Gamepad: ON"
                } else {
                    "Gamepad: OFF"
                },
                self.settings.gamepad_enabled,
                self.has_pointer && l.btn_gamepad.contains(mx, my),
                SUCCESS,
                chip_px,
                s,
                1.0,
            );
            draw_chip(
                ui_alpha,
                ui_text,
                l.btn_vibration,
                if self.settings.gamepad_vibration {
                    "Vibration: ON"
                } else {
                    "Vibration: OFF"
                },
                self.settings.gamepad_vibration,
                self.has_pointer && l.btn_vibration.contains(mx, my),
                GOLD,
                chip_px,
                s,
                1.0,
            );
            let deadzone_lbl = format!("Deadzone: {:.2}", self.settings.gamepad_deadzone);
            draw_chip(
                ui_alpha,
                ui_text,
                l.btn_deadzone,
                &deadzone_lbl,
                false,
                self.has_pointer && l.btn_deadzone.contains(mx, my),
                GOLD,
                chip_px,
                s,
                1.0,
            );
        }

        // Right column sliders
        let arena_frac = ((self.settings.arena_margin - ARENA_MARGIN_MIN)
            / (ARENA_MARGIN_MAX - ARENA_MARGIN_MIN))
            .clamp(0.0, 1.0);
        let arena_pct = (self.settings.arena_margin * 100.0).round() as i32;
        draw_sec(
            ui_text,
            l.right_x,
            l.top_y - 6.0 * s,
            &format!("Arena Scale: {arena_pct}%"),
            "",
        );
        draw_slider(
            ui_alpha,
            l.arena_slider,
            arena_frac,
            ACCENT,
            self.has_pointer && l.arena_slider.contains(mx, my),
            self.active_slider == Some(SliderId::ArenaMargin),
            false,
            s,
        );

        {
            let mus_pct = (self.settings.music_volume * 100.0).round() as i32;
            draw_sec(
                ui_text,
                l.right_x,
                l.top_y - 76.0 * s,
                &format!("Music Volume: {mus_pct}%"),
                "",
            );
            draw_slider(
                ui_alpha,
                l.music_slider,
                self.settings.music_volume,
                ACCENT,
                self.has_pointer && l.music_slider.contains(mx, my),
                self.active_slider == Some(SliderId::MusicVolume),
                false,
                s,
            );

            let sfx_pct = (self.settings.sfx_volume * 100.0).round() as i32;
            draw_sec(
                ui_text,
                l.right_x,
                l.top_y - 146.0 * s,
                &format!("SFX Volume: {sfx_pct}%"),
                "",
            );
            draw_slider(
                ui_alpha,
                l.sfx_slider,
                self.settings.sfx_volume,
                ACCENT,
                self.has_pointer && l.sfx_slider.contains(mx, my),
                self.active_slider == Some(SliderId::SfxVolume),
                false,
                s,
            );
        }

        // Visual FX + Shake
        draw_sec(
            ui_text,
            l.right_x,
            l.r_fx_y - 6.0 * s,
            "Feedback & Bloom",
            "",
        );
        let shake_lbl = match self.settings.shake_level.as_str() {
            "reduced" => "Shake: Reduced",
            "off" => "Shake: Off",
            _ => "Shake: Full",
        };
        draw_chip(
            ui_alpha,
            ui_text,
            l.btn_shake,
            shake_lbl,
            self.settings.shake_level == "full",
            self.has_pointer && l.btn_shake.contains(mx, my),
            ACCENT,
            chip_px,
            s,
            1.0,
        );
        draw_chip(
            ui_alpha,
            ui_text,
            l.btn_fx,
            if self.enable_advanced_fx {
                "Advanced FX: ON"
            } else {
                "Advanced FX: OFF"
            },
            self.enable_advanced_fx,
            self.has_pointer && l.btn_fx.contains(mx, my),
            SUCCESS,
            chip_px,
            s,
            1.0,
        );

        // Accessibility
        draw_sec(ui_text, l.right_x, l.r_acc_y - 6.0 * s, "Accessibility", "");
        draw_chip(
            ui_alpha,
            ui_text,
            l.btn_motion,
            if self.settings.reduced_motion {
                "Motion: Low"
            } else {
                "Motion: Full"
            },
            self.settings.reduced_motion,
            self.has_pointer && l.btn_motion.contains(mx, my),
            GOLD,
            chip_px,
            s,
            1.0,
        );
        draw_chip(
            ui_alpha,
            ui_text,
            l.btn_colorblind,
            if self.settings.colorblind_palette {
                "Colorblind: ON"
            } else {
                "Colorblind: OFF"
            },
            self.settings.colorblind_palette,
            self.has_pointer && l.btn_colorblind.contains(mx, my),
            GOLD,
            chip_px,
            s,
            1.0,
        );
        draw_chip(
            ui_alpha,
            ui_text,
            l.btn_contrast,
            if self.settings.high_contrast_hud {
                "HUD Plate: ON"
            } else {
                "HUD Plate: OFF"
            },
            self.settings.high_contrast_hud,
            self.has_pointer && l.btn_contrast.contains(mx, my),
            GOLD,
            chip_px,
            s,
            1.0,
        );

        draw_button(
            ui_alpha,
            ui_text,
            l.back_btn,
            &self.back_btn,
            pt_px(14.5, s, 10.5),
            s,
        );
        draw_icon(
            IconId::NavBack,
            l.back_btn.x + 20.0 * s,
            l.back_btn.y + l.back_btn.h * 0.5,
            8.0 * s,
            ACCENT,
            1.0,
            self.t,
            self.settings.reduced_motion,
            ui_alpha,
            ui_add,
        );
        // Leading Settings icons on Accessibility & Gameplay chips
        for (rect, icon_id, col) in [
            (l.btn_auto, IconId::SetAutofire, SUCCESS),
            (l.btn_pod, IconId::SetPodStyle, [100, 220, 255]),
            (l.btn_shake, IconId::SetShake, ACCENT),
            (l.btn_fx, IconId::SetFx, SUCCESS),
            (l.btn_motion, IconId::SetMotion, GOLD),
            (l.btn_colorblind, IconId::SetColorblind, GOLD),
            (l.btn_contrast, IconId::SetContrast, GOLD),
        ] {
            draw_icon(
                icon_id,
                rect.x + 12.0 * s,
                rect.y + rect.h * 0.5,
                6.5 * s,
                col,
                0.92,
                self.t,
                self.settings.reduced_motion,
                ui_alpha,
                ui_add,
            );
        }
        if let Some(rect) = self.focused_rect(&l) {
            let pad_x = 3.0 * s;
            let pad_y = if rect.h <= 14.0 * s { 8.0 * s } else { 2.0 * s };
            ui_alpha.panel_outline(
                rect.x - pad_x,
                rect.y - pad_y,
                rect.w + pad_x * 2.0,
                rect.h + pad_y * 2.0,
                8.0 * s,
                2.0 * s,
                linear_rgba([205, 242, 255], 235, 1.25),
            );
        }
    }
}

#[inline]
fn hs_fallback(s: f32) -> f32 {
    s
}

struct PhoneSettingsLayout {
    s: f32,
    d: f32,
    panel: UiRect,
    header_y: f32,
    header_h: f32,
    back_btn: UiRect,
    tabs: [UiRect; 4],
    body_x: f32,
    content_top: f32,
    row_h: f32,
    diff_btns: Vec<UiRect>,
    map_btns: Vec<UiRect>,
    btn_auto: UiRect,
    btn_pod: UiRect,
    arena_slider: UiRect,
    btn_stick_mode: UiRect,
    btn_handedness: UiRect,
    btn_deadzone: UiRect,
    btn_haptics: UiRect,
    btn_scale: UiRect,
    btn_opacity: UiRect,
    btn_shake: UiRect,
    btn_fx: UiRect,
    btn_motion: UiRect,
    btn_colorblind: UiRect,
    btn_contrast: UiRect,
    music_slider: UiRect,
    sfx_slider: UiRect,
}

struct SettingsLayout {
    s: f32,
    panel: UiRect,
    left_x: f32,
    right_x: f32,
    top_y: f32,
    y1: f32,
    y2: f32,
    y3: f32,
    y4: f32,
    r_fx_y: f32,
    r_acc_y: f32,
    diff_btns: Vec<UiRect>,
    map_btns: Vec<UiRect>,
    disp_btns: Vec<UiRect>,
    btn_auto: UiRect,
    btn_pod: UiRect,
    btn_gamepad: UiRect,
    btn_vibration: UiRect,
    btn_deadzone: UiRect,
    btn_touch_hand: UiRect,
    btn_touch_opacity: UiRect,
    btn_touch_haptics: UiRect,
    arena_slider: UiRect,
    music_slider: UiRect,
    sfx_slider: UiRect,
    btn_shake: UiRect,
    btn_fx: UiRect,
    btn_motion: UiRect,
    btn_colorblind: UiRect,
    btn_contrast: UiRect,
    back_btn: UiRect,
}

// ---------------------------------------------------------------------------
// Guide Screen
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideTab {
    Enemies,
    Powerups,
    Basics,
    Systems,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuideAction {
    None,
    Back,
}

#[derive(Debug, Clone)]
pub struct GuideEntry {
    pub key: &'static str,
    pub name: String,
    pub icon: &'static str,
    pub what: String,
    pub deal: String,
    pub lore: String,
    pub accent: [u8; 3],
}

const GUIDE_REGULAR_MODEL_KEYS: [&str; 11] = [
    "chaser", "bomber", "ranged", "sniper", "tank", "charger", "spitter", "flyer", "engineer",
    "swarm", "egg_sac",
];
const GUIDE_BOSS_MODEL_KEYS: [&str; 8] = [
    "boss_thunder",
    "boss_laser",
    "boss_trapmaster",
    "boss_swarmqueen",
    "boss_brute",
    "boss_abyss_gaze",
    "boss_womb_core",
    "boss_eclipse_archon",
];

/// Short, complete counterplay hints for the narrow menu preview.
fn spotlight_tip(key: &str) -> &'static str {
    match key {
        "chaser" => "Wait for its lunge line to lock, then cut sideways.",
        "ranged" => "Step out of the marked lane before the burst.",
        "sniper" => "Cross the beam line as soon as its aim locks.",
        "bomber" => "Leave the blast ring, then attack while it reloads.",
        "tank" => "Keep your distance. Its hull explodes on destruction.",
        "charger" => "Sidestep its charge and fire as it skids to a stop.",
        "swarm" => "Keep a gap open and thin the pack as it regroups.",
        "egg_sac" => "Destroy the nest before it hatches more swarmers.",
        "spitter" => "Watch the center line and slip through the spread.",
        "flyer" => "Move across its flight path to dodge the dive.",
        "engineer" => "Break its support line and stay clear of floor traps.",
        "boss_thunder" => "Dodge across the gaps between electric lines.",
        "boss_laser" => "Break the crystals to cut down the reflected beams.",
        "boss_trapmaster" => "Leave the molten pools and keep an escape lane.",
        "boss_swarmqueen" => "Clear the hatchlings before the next dive.",
        "boss_brute" => "Dash across its rush and avoid the impact cracks.",
        "boss_abyss_gaze" => "You can shoot through the cage. Overdrive breaks it.",
        "boss_womb_core" => "Dodge the spear lanes and move away from stakes.",
        "boss_eclipse_archon" => "Fight the pull and stay inside the bright wedge.",
        _ => "Check the Guide for this enemy's attack pattern.",
    }
}

fn is_guide_enemy_model(key: &str) -> bool {
    GUIDE_REGULAR_MODEL_KEYS.contains(&key) || GUIDE_BOSS_MODEL_KEYS.contains(&key)
}

fn is_guide_boss_model(key: &str) -> bool {
    GUIDE_BOSS_MODEL_KEYS.contains(&key)
}

fn draw_guide_model_preview(
    entry: &GuideEntry,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
    center: [f32; 2],
    facing: crate::sim::math::Vec2,
    scale: f32,
    time: f32,
    reduce_motion: bool,
) -> bool {
    if !is_guide_enemy_model(entry.key) {
        return false;
    }
    let preview_enemy =
        crate::sim::enemy::Enemy::new(0, crate::sim::math::Vec2::ZERO, 100, 80.0, entry.key);
    if is_guide_boss_model(entry.key) {
        crate::render::models3d::draw_boss_model(
            &preview_enemy,
            alpha,
            add,
            center,
            facing,
            scale,
            time,
            0.0,
            entry.accent,
            reduce_motion,
        )
    } else {
        crate::render::models3d::draw_enemy_model(
            &preview_enemy,
            alpha,
            add,
            center,
            facing,
            scale,
            -0.06,
            0.0,
            time,
            0.0,
            1.0,
            entry.accent,
            reduce_motion,
        )
    }
}

/// Draws recognizable symbols for enemy-guide concepts that do not have a unique 3D hull.
/// The 19 actual enemy and boss dossiers use their corresponding rotating 3D model instead.
fn draw_enemy_guide_symbol(
    key: &str,
    x: f32,
    y: f32,
    scale: f32,
    accent: [u8; 3],
    batch: &mut SdfBatch,
) -> bool {
    let color = linear_rgba(accent, 245, 1.25);
    let thin = (1.8 * scale).max(1.0);
    let dot = |batch: &mut SdfBatch, px: f32, py: f32| {
        batch.circle(px, py, 2.2 * scale, color);
    };
    match key {
        "volatile" => {
            let points = [
                [x, y + 11.0 * scale],
                [x + 3.4 * scale, y + 4.0 * scale],
                [x + 10.0 * scale, y + 5.5 * scale],
                [x + 5.0 * scale, y],
                [x + 10.0 * scale, y - 6.0 * scale],
                [x + 2.5 * scale, y - 4.3 * scale],
                [x, y - 11.0 * scale],
                [x - 2.5 * scale, y - 4.3 * scale],
                [x - 10.0 * scale, y - 6.0 * scale],
                [x - 5.0 * scale, y],
                [x - 10.0 * scale, y + 5.5 * scale],
                [x - 3.4 * scale, y + 4.0 * scale],
            ];
            batch.polyline_closed(&points, thin, color);
            batch.circle(x, y, 2.5 * scale, color);
        }
        "swift" => {
            for offset in [-5.0_f32, 0.0, 5.0] {
                batch.line(
                    x - 8.0 * scale,
                    y + offset * scale - 3.0 * scale,
                    x + 1.0 * scale,
                    y + offset * scale,
                    thin,
                    color,
                );
                batch.line(
                    x + 1.0 * scale,
                    y + offset * scale,
                    x - 8.0 * scale,
                    y + offset * scale + 3.0 * scale,
                    thin,
                    color,
                );
            }
            batch.line(x + 2.0 * scale, y, x + 10.0 * scale, y, thin, color);
        }
        "shielded" => {
            let points = [
                [x, y + 11.0 * scale],
                [x + 9.0 * scale, y + 7.0 * scale],
                [x + 8.0 * scale, y - 2.0 * scale],
                [x, y - 11.0 * scale],
                [x - 8.0 * scale, y - 2.0 * scale],
                [x - 9.0 * scale, y + 7.0 * scale],
            ];
            batch.polyline_closed(&points, thin, color);
            batch.line(x - 4.0 * scale, y, x + 4.0 * scale, y, thin, color);
        }
        "splitter" => {
            batch.line(x, y - 8.0 * scale, x, y - 1.0 * scale, thin, color);
            batch.line(
                x,
                y - 1.0 * scale,
                x - 8.0 * scale,
                y + 7.0 * scale,
                thin,
                color,
            );
            batch.line(
                x,
                y - 1.0 * scale,
                x + 8.0 * scale,
                y + 7.0 * scale,
                thin,
                color,
            );
            dot(batch, x, y - 9.0 * scale);
            dot(batch, x - 9.0 * scale, y + 8.0 * scale);
            dot(batch, x + 9.0 * scale, y + 8.0 * scale);
        }
        "reflector" => {
            batch.line(
                x - 10.0 * scale,
                y - 5.0 * scale,
                x - 1.0 * scale,
                y,
                thin,
                color,
            );
            batch.line(
                x - 1.0 * scale,
                y,
                x + 8.0 * scale,
                y + 6.0 * scale,
                thin,
                color,
            );
            batch.line(
                x + 8.0 * scale,
                y + 6.0 * scale,
                x + 2.0 * scale,
                y + 10.0 * scale,
                thin,
                color,
            );
            batch.line(
                x + 8.0 * scale,
                y + 6.0 * scale,
                x + 8.0 * scale,
                y - 1.0 * scale,
                thin,
                color,
            );
            batch.circle(x - 1.0 * scale, y, 2.4 * scale, color);
        }
        "mender" => {
            batch.ring(x, y, 9.5 * scale, 9.5 * scale, thin, color);
            batch.line(x - 5.0 * scale, y, x + 5.0 * scale, y, 2.6 * scale, color);
            batch.line(x, y - 5.0 * scale, x, y + 5.0 * scale, 2.6 * scale, color);
            dot(batch, x - 10.0 * scale, y - 8.0 * scale);
            dot(batch, x + 10.0 * scale, y + 8.0 * scale);
        }
        "warden" => {
            batch.ring(x, y, 7.0 * scale, 7.0 * scale, thin, color);
            for (angle_x, angle_y) in [(-8.0_f32, 7.0_f32), (8.0, 7.0), (0.0, -10.0)] {
                batch.line(x, y, x + angle_x * scale, y + angle_y * scale, thin, color);
                dot(batch, x + angle_x * scale, y + angle_y * scale);
            }
        }
        "boss_personas" => {
            batch.line(
                x - 7.0 * scale,
                y - 2.0 * scale,
                x,
                y + 7.0 * scale,
                thin,
                color,
            );
            batch.line(
                x,
                y + 7.0 * scale,
                x + 7.0 * scale,
                y - 2.0 * scale,
                thin,
                color,
            );
            batch.line(
                x + 7.0 * scale,
                y - 2.0 * scale,
                x - 7.0 * scale,
                y - 2.0 * scale,
                thin,
                color,
            );
            for angle in [0.0_f32, 2.094, 4.189] {
                dot(
                    batch,
                    x + angle.cos() * 8.0 * scale,
                    y + angle.sin() * 8.0 * scale,
                );
            }
            batch.circle(x, y, 2.5 * scale, color);
        }
        "boss_rage" => {
            let left = [
                [x - 8.0 * scale, y - 6.0 * scale],
                [x - 5.0 * scale, y + 4.0 * scale],
                [x - 1.0 * scale, y - 6.0 * scale],
            ];
            let center = [
                [x - 4.0 * scale, y - 7.0 * scale],
                [x, y + 10.0 * scale],
                [x + 4.0 * scale, y - 7.0 * scale],
            ];
            let right = [
                [x + 1.0 * scale, y - 6.0 * scale],
                [x + 6.0 * scale, y + 4.0 * scale],
                [x + 9.0 * scale, y - 6.0 * scale],
            ];
            batch.polyline_closed(&left, thin, color);
            batch.polyline_closed(&center, thin, color);
            batch.polyline_closed(&right, thin, color);
        }
        _ => return false,
    }
    true
}

pub struct GuideScreen {
    pub tab: GuideTab,
    pub page: usize,
    t: f32,
    reduce_motion: bool,
    hovered_pos: [f32; 2],
    has_pointer: bool,
    btn_enemies: ButtonStyle,
    btn_powerups: ButtonStyle,
    btn_basics: ButtonStyle,
    btn_systems: ButtonStyle,
    btn_prev: ButtonStyle,
    btn_next: ButtonStyle,
    btn_back: ButtonStyle,
}

impl Default for GuideScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl GuideScreen {
    pub fn new() -> Self {
        Self {
            tab: GuideTab::Enemies,
            page: 0,
            t: 0.0,
            reduce_motion: false,
            hovered_pos: [0.0, 0.0],
            has_pointer: false,
            btn_enemies: ButtonStyle::new("Enemies", PANEL, ACCENT),
            btn_powerups: ButtonStyle::new("Powerups", PANEL, ACCENT),
            btn_basics: ButtonStyle::new("Basics", PANEL, ACCENT),
            btn_systems: ButtonStyle::new("Systems", PANEL, ACCENT),
            btn_prev: ButtonStyle::new("Prev", PANEL, ACCENT),
            btn_next: ButtonStyle::new("Next", PANEL, ACCENT),
            btn_back: ButtonStyle::new("Back", [85, 110, 150], ACCENT),
        }
    }

    pub fn open(&mut self) {
        self.page = 0;
    }

    pub fn update(&mut self, dt: f32, view_w: u32, view_h: u32, reduce_motion: bool) {
        self.reduce_motion = reduce_motion;
        if !reduce_motion {
            self.t += dt;
        }
        let l = self.layout(view_w, view_h);
        let [mx, my] = self.hovered_pos;
        self.btn_enemies.selected = self.tab == GuideTab::Enemies;
        self.btn_powerups.selected = self.tab == GuideTab::Powerups;
        self.btn_basics.selected = self.tab == GuideTab::Basics;
        self.btn_systems.selected = self.tab == GuideTab::Systems;

        self.btn_enemies.update_hover(
            self.has_pointer && l.btn_enemies.contains(mx, my),
            dt,
            reduce_motion,
        );
        self.btn_powerups.update_hover(
            self.has_pointer && l.btn_powerups.contains(mx, my),
            dt,
            reduce_motion,
        );
        self.btn_basics.update_hover(
            self.has_pointer && l.btn_basics.contains(mx, my),
            dt,
            reduce_motion,
        );
        self.btn_systems.update_hover(
            self.has_pointer && l.btn_systems.contains(mx, my),
            dt,
            reduce_motion,
        );
        self.btn_prev.update_hover(
            self.has_pointer && l.btn_prev.contains(mx, my),
            dt,
            reduce_motion,
        );
        self.btn_next.update_hover(
            self.has_pointer && l.btn_next.contains(mx, my),
            dt,
            reduce_motion,
        );
        self.btn_back.update_hover(
            self.has_pointer && l.btn_back.contains(mx, my),
            dt,
            reduce_motion,
        );
    }

    pub fn on_mouse_move(&mut self, x: f32, y: f32) {
        self.hovered_pos = [x, y];
        self.has_pointer = true;
    }

    pub fn on_mouse_press(
        &mut self,
        x: f32,
        y: f32,
        view_w: u32,
        view_h: u32,
        colorblind: bool,
    ) -> GuideAction {
        let l = self.layout(view_w, view_h);
        if l.btn_back.contains(x, y) {
            return GuideAction::Back;
        }
        if l.btn_enemies.contains(x, y) {
            self.tab = GuideTab::Enemies;
            self.page = 0;
        } else if l.btn_powerups.contains(x, y) {
            self.tab = GuideTab::Powerups;
            self.page = 0;
        } else if l.btn_basics.contains(x, y) {
            self.tab = GuideTab::Basics;
            self.page = 0;
        } else if l.btn_systems.contains(x, y) {
            self.tab = GuideTab::Systems;
            self.page = 0;
        } else if l.btn_prev.contains(x, y) {
            let pages = self.total_pages(l.rows_per_page, colorblind);
            self.page = ((self.page as isize) - 1).rem_euclid(pages as isize) as usize;
        } else if l.btn_next.contains(x, y) {
            let pages = self.total_pages(l.rows_per_page, colorblind);
            self.page = ((self.page as isize) + 1).rem_euclid(pages as isize) as usize;
        }
        GuideAction::None
    }

    pub fn on_key(
        &mut self,
        page_delta: isize,
        tab_step: bool,
        back: bool,
        view_w: u32,
        view_h: u32,
        colorblind: bool,
    ) -> GuideAction {
        if back {
            return GuideAction::Back;
        }
        if tab_step {
            self.tab = match self.tab {
                GuideTab::Enemies => GuideTab::Powerups,
                GuideTab::Powerups => GuideTab::Basics,
                GuideTab::Basics => GuideTab::Systems,
                GuideTab::Systems => GuideTab::Enemies,
            };
            self.page = 0;
            return GuideAction::None;
        }
        if page_delta != 0 {
            let l = self.layout(view_w, view_h);
            let pages = self.total_pages(l.rows_per_page, colorblind);
            self.page = ((self.page as isize) + page_delta).rem_euclid(pages as isize) as usize;
        }
        GuideAction::None
    }

    fn entries(&self, colorblind: bool) -> Vec<GuideEntry> {
        match self.tab {
            GuideTab::Enemies => Self::enemy_entries(colorblind),
            GuideTab::Powerups => Self::powerup_entries(),
            GuideTab::Basics => Self::basics_entries(),
            GuideTab::Systems => Self::systems_entries(),
        }
    }

    fn total_pages(&self, per_page: usize, colorblind: bool) -> usize {
        let len = self.entries(colorblind).len();
        ((len + per_page - 1) / per_page.max(1)).max(1)
    }

    fn enemy_entries(cb: bool) -> Vec<GuideEntry> {
        let split_hp = (ELITE_SPLIT_HP_FRAC * 100.0).round() as i32;
        let rage_hp = (BOSS_RAGE_HP_FRAC * 100.0).round() as i32;
        let rage_cd = ((1.0 - BOSS_RAGE_COOLDOWN_MULT) * 100.0).round() as i32;
        let ward_dr = ((1.0 - ELITE_WARD_DAMAGE_MULT) * 100.0).round() as i32;
        let e = |key: &'static str,
                 name: &str,
                 icon: &'static str,
                 what: &str,
                 deal: &str,
                 lore: &str| GuideEntry {
            key,
            name: name.to_string(),
            icon,
            what: what.to_string(),
            deal: deal.to_string(),
            lore: lore.to_string(),
            accent: enemy_color(key, cb),
        };
        vec![
            e("chaser", "Chaser", "C", "Presses close with evasive steps, then locks a heading and commits to a short lunge.", "Change direction after its lunge line locks; do not kite in a straight line.", "Always hungry for your thruster wake."),
            e("ranged", "Ranged", "R", "Holds a firing distance, marks a lane, releases a one- or two-shot burst, then relocates.", "Leave the marked lane before the first shot; cross back between burst shots.", "Locks a firing lane before slipping back."),
            e("sniper", "Sniper", "SN", "Keeps long range, dodges while repositioning, then locks and fires a high-damage laser lane.", "Break the line during the bright windup; move across the committed beam after the lock settles.", "A patient scope with a single, punishing answer."),
            e("bomber", "Bomber", "B", "Reads nearby squadmates and arena walls, predicts your escape pocket, marks the blast ring, and lobs a slow-fuse bomb to flush you out.", "Leave the amber blast ring before detonation, then punish the Bomber while it reloads.", "Loads unstable cores and drops them right on your exit."),
            e("tank", "Tank", "T", "A slow armored hull that smoothly tracks with its turret, pushes faster at mid-close range, marks a long cannon lane (or 2-round burst during surges), and bursts on death.", "Cross the marked cannon lane before the shot; keep clear when the Tank is about to be destroyed.", "Built to anchor the frontline and screen lighter escorts."),
            e("charger", "Charger", "CH", "Repositions to charge distance, locks a heading, then commits to a fast straight-line attack with a brief skid brake on recovery.", "Wait for its lane to lock, then sidestep across it instead of running along the line.", "A coil-spring hull waiting to snap forward."),
            e("swarm", "Swarmer", "SW", "Three spawn-keyed packs cycle through encircle, a short surge tell, a committed dive, and regroup.", "Keep an exit route through the ring; use each regroup lull to thin the pack.", "One fighter is harmless; coordinated entry closes routes."),
            e("egg_sac", "Egg Sac", "EG", "Stationary nest hatches up to three Swarmers after its 4s timer, if the arena spawn cap allows.", "Destroy the sac before the timer expires; the cap can limit how many hatch.", "An unattended nest converts time into pressure."),
            e("spitter", "Spitter", "SP", "Strafes, marks the center of its aim, then reacts to your movement with either a tight 3-shot lane or a wide 4-shot sweep.", "Watch its bright center line, then move across the fan as it opens.", "Reactive scatter keeps careless pods pinned."),
            e("flyer", "Flyer", "FL", "Circles at close range, marks a destination, then commits to a fast cross-lane dash.", "Change direction after its destination locks; spread fire along its committed path.", "Wings tuned for tight arena banks."),
            e("engineer", "Engineer", "EN", "Plants delayed mines at chokepoints, grants up to 8 shield to nearby allies, and fires a telegraphed arc-bolt when mines are capped.", "Leave the mine marker before it arms and focus the Engineer before its next shield pulse.", "A fabricator that turns time into mines and allied shields."),
            e("boss_thunder", "Boss: Storm Sovereign", "SS", "Chains rapid multi-blinks leaving energized electric tripwires, locks converging thunder cross-cages, and channels a Phase III spiral storm surge.", "Move during each vanish, step clear of the blink tripwires, and cross between the marked cage rails.", "A storm that turns every pause into a target."),
            e("boss_laser", "Boss: Prisma Overlord", "PO", "Sweeps opposed front-and-rear laser scissors (up to a 4-beam windmill), deploys destructible refraction crystals that split feeder beams into tri-lanes, and fires led prism fans.", "Rotate with the opposed sweep and shatter refraction crystals before they refract across the arena.", "Its charge shows the full danger arc before the sweep begins."),
            e("boss_trapmaster", "Boss: Forge Warden", "FW", "Sculpts horseshoe spike funnels and barricades synced with forge fans, lobs molten slag bombs that leave burning pools, and telegraphs Engineer call-ins.", "Exit the horseshoe mouth early, keep clear of molten pools, and interrupt its Engineer escort.", "It attacks the space you plan to occupy."),
            e("boss_swarmqueen", "Boss: Brood Matriarch", "BM", "Launches parabolic artillery eggs to opposite flanks, rallies live Swarmers into synchronized dives alongside led acid fans, and sweeps across the arena dropping spore pods.", "Intercept flank eggs before they hatch, strafe across her acid fan, and avoid her spore-pod wake.", "Every ignored egg becomes another problem."),
            e("boss_brute", "Boss: Gorgon Juggernaut", "GJ", "Chains up to three led bull-rushes with wall-shatter rings, triggers open-arena seismic stomps with 3 linear fissures if you circle close, and heaves molten boulders from range.", "Sidestep each charge lane, watch for the 3 seismic fissures at close range, and punish its wall stun.", "Every wall strike turns the arena into a second weapon."),
            e("boss_abyss_gaze", "Boss: Ocular Abyss", "OA", "Casts a glowing violet containment cage that restricts ship movement (while letting all your shots pass freely), rains choreographed Void Meteors inside, and sweeps twin iris scissor beams.", "Keep firing straight through the cage walls while weaving through Void Meteor rings, or shatter the cage with Overdrive Ultra.", "A predatory rift that shrinks your floor without blocking your guns."),
            e("boss_womb_core", "Boss: Origin Nexus", "ON", "Materializes a hovering crescent phalanx of crystal spears that lock on and launch sequentially, embeds chain-detonating pulse stakes, and marks your position, a point ahead of the boss, or a predicted spot for its delayed Heartbeat Nova.", "Strafe rhythmically as each spear laser locks on, clear the embedded stake zones, and punish while its rib cage opens.", "Precision artillery suspended in precessing gimbal rings."),
            e("boss_eclipse_archon", "Boss: Eclipse Archon", "EA", "Hurls 8 returning boomerang crown lances, invokes Totality with an escapable gravity pull and rotating bright Safe-Corona wedge, and fires shifting safe-gap eclipse volleys.", "Stay inside the rotating cyan corona wedge during Totality, track returning lances, and ride the shifting burst gap.", "Solar corona and black-hole gravity locked in one shifting crown."),
            GuideEntry {
                key: "boss_personas",
                name: "Boss Combat Personas".to_string(),
                icon: "AI",
                what: "AGGRESSIVE bosses favor quick pressure; CAUTIOUS bosses may hold more range or use broader lanes; TRICKSTER bosses may shift orbit or lead your path. Each hull combines these traits differently.".to_string(),
                deal: "Read the persona above the boss health bar. Change direction against a leading pulse and watch the boss's movement before committing to a lane.".to_string(),
                lore: "The same war machine can fight with a different instinct.".to_string(),
                accent: [190, 150, 255],
            },
            GuideEntry {
                key: "volatile",
                name: "Elite: Volatile".to_string(),
                icon: "VO",
                what: format!("Below 40% hull surges 15% faster with a pulsing danger ring; detonates on death within {ELITE_VOLATILE_BLAST_RADIUS:.0} units, dealing {ELITE_VOLATILE_BLAST_DAMAGE} to nearby enemies and 20 to you."),
                deal: "Finish it from range and leave its blast circle before the final hit.".to_string(),
                lore: "A cracked reactor with a very short fuse.".to_string(),
                accent: elite_affix_color("volatile"),
            },
            GuideEntry {
                key: "swift",
                name: "Elite: Swift".to_string(),
                icon: "SW",
                what: format!("Moves {:.0}% faster and performs a brief Slipstream lateral burst every 3.2s when aimed at or dodging.", (ELITE_SWIFT_SPEED_MULT - 1.0) * 100.0),
                deal: "Lead your shots, anticipate its sidestep burst, and dash if it cuts off your lane.".to_string(),
                lore: "Overclocked thrusters leave a bright cyan wake.".to_string(),
                accent: elite_affix_color("swift"),
            },
            GuideEntry {
                key: "shielded",
                name: "Elite: Shielded".to_string(),
                icon: "SH",
                what: format!("Starts with a shield equal to {:.0}% of its hull and channels a 0.8s Aegis Recharge (+35% shield) if left undamaged for 3.5s.", ELITE_SHIELDED_HP_FRAC * 100.0),
                deal: "Tag it during its cyan recharge ring to interrupt Aegis Recharge and break its barrier.".to_string(),
                lore: "A portable barrier layered over an upgraded frame.".to_string(),
                accent: elite_affix_color("shielded"),
            },
            GuideEntry {
                key: "splitter",
                name: "Elite: Splitter".to_string(),
                icon: "SL",
                what: format!("On death triggers a 0.35s mitosis fracture ring before splitting into {ELITE_SPLIT_COUNT} copies at {split_hp}% HP each."),
                deal: "Step back from the amber fracture ring and sweep the halves quickly; they never split again.".to_string(),
                lore: "Fragments of the same frame, one generation deep.".to_string(),
                accent: elite_affix_color("splitter"),
            },
            GuideEntry {
                key: "reflector",
                name: "Elite: Reflector".to_string(),
                icon: "RF",
                what: format!("Every {ELITE_REFLECT_COOLDOWN:.0}s intercepts a direct shot, flashes a 0.16s bounce line, and fires back a capped bolt."),
                deal: "Watch its flash, then leave the bounce line.".to_string(),
                lore: "It turns your own damage back on you.".to_string(),
                accent: elite_affix_color("reflector"),
            },
            GuideEntry {
                key: "mender",
                name: "Elite: Mender".to_string(),
                icon: "MD",
                what: format!("Holds backline escort cover behind injured squadmates and heals up to 2 lowest-HP allies for {ELITE_MENDER_HEAL} + 12% max HP every {ELITE_MENDER_INTERVAL:.1}s within {ELITE_MENDER_RADIUS:.0} units."),
                deal: "Flank around the frontline to eliminate the Mender before its green tether resets wounded enemies.".to_string(),
                lore: "A salvage rig repurposed into a battlefield medic.".to_string(),
                accent: elite_affix_color("mender"),
            },
            GuideEntry {
                key: "warden",
                name: "Elite: Warden".to_string(),
                icon: "WD",
                what: format!("Escorts high-threat allies and protects nearby squadmates from {ward_dr}% of incoming damage within {ELITE_WARD_RADIUS:.0} units; it does not shield itself."),
                deal: "Focus the exposed Warden before spending heavy shots on guarded allies (Ultra bypasses its ward).".to_string(),
                lore: "A shield lattice that turns nearby hulls into a formation.".to_string(),
                accent: elite_affix_color("warden"),
            },
            GuideEntry {
                key: "boss_rage",
                name: "Boss Rage".to_string(),
                icon: "RG",
                what: format!("At {rage_hp}% HP: cooldowns shrink {rage_cd}%, +{BOSS_RAGE_EXTRA_PROJECTILES} shot per volley."),
                deal: "Save a dash or defensive ability for the faster final pattern; keep moving until the opening returns.".to_string(),
                lore: format!("Rage begins at {rage_hp}% health and makes every boss attack more urgent."),
                accent: [255, 95, 110],
            },
        ]
    }

    fn powerup_entries() -> Vec<GuideEntry> {
        crate::render::powerup_art::POWERUP_CATALOG
            .iter()
            .map(|m| GuideEntry {
                key: m.key,
                name: format!("{} ({})", m.name, m.short_code),
                icon: m.short_code,
                what: format!(
                    "[{}] {}",
                    crate::render::powerup_art::tier_label(m.tier),
                    m.what
                ),
                deal: crate::sim::powerup::powerup_timing_description(m.key)
                    .map(|timing| format!("{} {}", m.deal, timing))
                    .unwrap_or_else(|| m.deal.to_string()),
                lore: m.lore.to_string(),
                accent: powerup_color(m.key),
            })
            .collect()
    }

    fn basics_entries() -> Vec<GuideEntry> {
        vec![
            GuideEntry {
                key: "move",
                name: "Movement & Dash (WASD / Left Stick + Space / A)".to_string(),
                icon: "MV",
                what: "Steer with WASD, arrows or the left stick. Dash with Space or A for brief invulnerability. Press F to switch between automatic and manual fire.".to_string(),
                deal: "Dash across enemy volleys or Brute telegraph lanes cleanly.".to_string(),
                lore: "Inertia stays crisp unless Drift mutator is active.".to_string(),
                accent: ACCENT,
            },
            GuideEntry {
                key: "boost",
                name: "Afterburner Boost (Shift) & Ultra Overdrive (Q / RMB)".to_string(),
                icon: "BS",
                what: "Boost with Shift to move faster and take 35% less damage. Tap Q or right click to cycle Beam, Tri and Shock. Hold for 0.3s with 3 charges for Wave or 4 for Cataclysm.".to_string(),
                deal: "Save 3-4 Ultra charges to shatter boss cages, wipe projectiles/hazards, and cleave 1-2 full boss phase bars.".to_string(),
                lore: "Overdrive tiers scale from precision beam to sweeping crescent wave to full-arena cataclysm.".to_string(),
                accent: GOLD,
            },
            GuideEntry {
                key: "combo",
                name: "Combo Meter & Waves".to_string(),
                icon: "CB",
                what: "Rapid kills build Combo to 8x; the wave HUD names the enemy types in each mix. New roles arrive in stages, and bosses appear every 5th wave.".to_string(),
                deal: "Read the enemy names under the wave number to learn each threat before later combinations. Boss clears grant Temp Boon + Perm Upgrade cards.".to_string(),
                lore: "Achievements come from kills, bosses, dashes, arenas and more. Some are secret. They also unlock Hangar skins.".to_string(),
                accent: SUCCESS,
            },
        ]
    }

    fn systems_entries() -> Vec<GuideEntry> {
        let mut out = vec![
            GuideEntry {
                key: "hangar",
                name: format!("Hangar ({} Skins, {} Achievements)", SKINS.len(), ACHIEVEMENTS.len()),
                icon: "HG",
                what: format!("Unlock {} pod skins via Wave, Score, Kill, Boss, or Achievement milestones.", SKINS.len()),
                deal: "Equips recolor your pod, antenna, glow trail, and projectile palette.".to_string(),
                lore: "Unlocked milestones save automatically after every run.".to_string(),
                accent: ACCENT,
            },
            GuideEntry {
                key: "daily",
                name: "Daily Challenge".to_string(),
                icon: "DY",
                what: "One fixed UTC date, seed, Normal difficulty, Circle arena, and mutator for everyone. Regular-run difficulty, arena, and mutator choices do not change the challenge; the arena view scales to your screen shape.".to_string(),
                deal: "The daily mutator's score bonus is shown beside its name. Your personal record is saved per UTC date: higher score wins, then furthest wave breaks a tie.".to_string(),
                lore: "Press Daily Challenge on the title screen to launch the shared UTC challenge. Auto-fire and accessibility settings remain yours to choose.".to_string(),
                accent: [150, 150, 255],
            },
            GuideEntry {
                key: "arena_shapes",
                name: "Open Arena Shapes".to_string(),
                icon: "AR",
                what: "Choose Circle, Donut, Cross, or Diamond boundaries. New runs use open arenas without cover objects or projectile-blocking obstacles.".to_string(),
                deal: "Read each boundary shape to route around charges and keep moving through incoming fire.".to_string(),
                lore: "The arena outline defines the combat lanes; no interior cover blocks a clear shot.".to_string(),
                accent: [105, 205, 230],
            },
            GuideEntry {
                key: "run_relics",
                name: "Boss Relics".to_string(),
                icon: "RL",
                what: "Every boss clear offers a temporary boon followed by a run upgrade. Each run draft offers a unique relic while any remain. Relics can change how Dash, Boost, Ultra, weapons, and scoring interact.".to_string(),
                deal: "Relics stay active for the rest of the run and appear as labeled HUD badges.".to_string(),
                lore: "Choose a relic to steer your build, then adapt your route and dodges around it.".to_string(),
                accent: [194, 132, 255],
            },
            GuideEntry {
                key: "events",
                name: "Arena Events (Meteor / Nebula / Solar Flare)".to_string(),
                icon: "EV",
                what: "Meteor impacts and Solar Flares damage enemies as well as your pod; Nebula shields nearby enemies.".to_string(),
                deal: "Frontliners keep pressing while ranged enemies may dodge a marked impact; leave before the flare sweep reaches you.".to_string(),
                lore: "Nebula cover favors enemy packs; meteor craters and flare lanes can break them apart.".to_string(),
                accent: [255, 175, 90],
            },
        ];
        for m in MUTATORS {
            out.push(GuideEntry {
                key: m.id,
                name: format!("Mutator: {} ({})", m.name, format_score_mult(m.score_mult)),
                icon: "MT",
                what: m.description.to_string(),
                deal: format!(
                    "Combines multiplicatively with other mutators for {} score bonus.",
                    format_score_mult(m.score_mult)
                ),
                lore: "Toggle any combination on the Main Menu before hitting Play.".to_string(),
                accent: GOLD,
            });
        }
        out
    }

    fn layout(&self, view_w: u32, view_h: u32) -> GuideLayout {
        let safe = ui_safe_rect(view_w, view_h);
        let w = safe.w;
        let h = safe.h;
        let s = ui_scale_cap(ui_scale(view_w, view_h), 1.25)
            .min(h / 430.0)
            .min(w / 620.0);
        let cx = safe.x + w * 0.5;
        let panel_w = (w * 0.94).min(1220.0 * s);
        let panel_h = (h * 0.88).min(760.0 * s).max(200.0);
        let panel_x = cx - panel_w * 0.5;
        let panel_y = (safe.y + 12.0 * s).max(safe.y + (h - panel_h) * 0.5);
        let panel = UiRect::new(panel_x, panel_y, panel_w, panel_h);

        let top_y = panel_y + panel_h - 68.0 * s;
        let pad = 20.0 * s;
        let tab_gap = 8.0 * s;
        let tab_h = 44.0 * s;
        let back_w = (150.0 * s).min(panel_w * 0.24);
        let avail_tabs = (panel_w - pad * 2.0 - back_w - tab_gap * 4.0).max(160.0 * s);
        let tab_w = (136.0 * s).min(avail_tabs / 4.0);
        let tx = panel_x + pad;
        let btn_enemies = UiRect::new(tx, top_y, tab_w, tab_h);
        let btn_powerups = UiRect::new(tx + (tab_w + tab_gap), top_y, tab_w, tab_h);
        let btn_basics = UiRect::new(tx + 2.0 * (tab_w + tab_gap), top_y, tab_w, tab_h);
        let btn_systems = UiRect::new(tx + 3.0 * (tab_w + tab_gap), top_y, tab_w, tab_h);

        let btn_back = UiRect::new(panel_x + panel_w - back_w - pad, top_y, back_w, tab_h);

        let row_top = top_y - 22.0 * s;
        let row_h = 86.0 * s;
        let row_gap = 10.0 * s;
        let nav_top = panel_y + 72.0 * s;
        let rows_per_page =
            (((row_top - nav_top + row_gap) / (row_h + row_gap)).floor() as usize).clamp(1, 5);

        let btn_prev = UiRect::new(panel_x + 24.0 * s, panel_y + 14.0 * s, 118.0 * s, 42.0 * s);
        let btn_next = UiRect::new(
            btn_prev.x + btn_prev.w + 12.0 * s,
            btn_prev.y,
            118.0 * s,
            42.0 * s,
        );

        GuideLayout {
            s,
            cx,
            panel,
            btn_enemies,
            btn_powerups,
            btn_basics,
            btn_systems,
            btn_prev,
            btn_next,
            btn_back,
            row_top,
            row_h,
            row_gap,
            rows_per_page,
        }
    }

    pub fn draw(
        &self,
        ui_alpha: &mut SdfBatch,
        ui_add: &mut SdfBatch,
        ui_text: &mut TextBatch,
        fonts: &FontPack,
        view_w: u32,
        view_h: u32,
        colorblind: bool,
    ) {
        let l = self.layout(view_w, view_h);
        let s = l.s;
        let w = view_w as f32;
        let h = view_h as f32;

        ui_alpha.panel(0.0, 0.0, w, h, 0.0, linear_rgba(BACKGROUND, 195, 1.0));
        ui_text.draw_hdr(
            "FIELD GUIDE",
            FontId::Head,
            pt_px(28.0, s, 18.0),
            l.cx,
            h - 42.0 * s,
            AlignX::Center,
            AlignY::Center,
            TEXT,
            1.0,
            true,
        );
        let sub = match self.tab {
            GuideTab::Enemies => "Enemy dossiers, threat cues, and fast counterplay.",
            GuideTab::Powerups => "Powerup effects, timing advice, and field notes.",
            GuideTab::Basics => "Core controls, movement rules, and run-flow fundamentals.",
            GuideTab::Systems => {
                "Hangar, achievements, mutators, daily runs, arena terrain, and events."
            }
        };
        ui_text.draw(
            sub,
            FontId::Regular,
            pt_px(12.0, s, 9.5),
            l.cx,
            h - 74.0 * s,
            AlignX::Center,
            AlignY::Center,
            MUTED,
            235,
            true,
        );

        draw_panel(
            ui_alpha,
            l.panel,
            10.0 * s,
            1.8,
            PANEL,
            215,
            ACCENT,
            75,
            6.0 * s,
        );

        let tab_px = pt_px(14.0, s, 10.5);
        draw_button(
            ui_alpha,
            ui_text,
            l.btn_enemies,
            &self.btn_enemies,
            tab_px,
            s,
        );
        draw_button(
            ui_alpha,
            ui_text,
            l.btn_powerups,
            &self.btn_powerups,
            tab_px,
            s,
        );
        draw_button(ui_alpha, ui_text, l.btn_basics, &self.btn_basics, tab_px, s);
        draw_button(
            ui_alpha,
            ui_text,
            l.btn_systems,
            &self.btn_systems,
            tab_px,
            s,
        );
        draw_button(ui_alpha, ui_text, l.btn_back, &self.btn_back, tab_px, s);

        let entries = self.entries(colorblind);
        let total_pages = ((entries.len() + l.rows_per_page - 1) / l.rows_per_page).max(1);
        let page = self.page.min(total_pages - 1);
        let start = page * l.rows_per_page;
        let end = (start + l.rows_per_page).min(entries.len());

        let row_x = l.panel.x + 24.0 * s;
        let row_w = l.panel.w - 48.0 * s;
        for (i, entry) in entries[start..end].iter().enumerate() {
            let y = l.row_top - ((i + 1) as f32) * l.row_h - (i as f32) * l.row_gap;
            let r = UiRect::new(row_x, y, row_w, l.row_h);
            let pulse = 0.5 + 0.5 * (self.t * 2.5 + (i as f32) * 1.1).sin();

            draw_panel(
                ui_alpha,
                r,
                7.0 * s,
                1.3,
                mix_rgb(PANEL, [26, 44, 68], 0.45),
                205,
                entry.accent,
                (90.0 + 50.0 * pulse) as u8,
                2.0 * s,
            );
            ui_alpha.panel(
                row_x,
                y,
                (5.0 * s).max(4.0),
                l.row_h,
                2.0,
                linear_rgba(entry.accent, 235, 1.0),
            );

            let icon_x = row_x + 30.0 * s;
            let icon_y = y + l.row_h * 0.5;
            if self.tab == GuideTab::Powerups {
                crate::render::powerup_art::draw_powerup_emblem(
                    entry.key,
                    icon_x,
                    icon_y,
                    14.5 * s,
                    entry.accent,
                    1.0,
                    self.t,
                    ui_alpha,
                    ui_add,
                );
            } else {
                let mut drew_3d = false;
                if self.tab == GuideTab::Enemies {
                    if is_guide_enemy_model(entry.key) {
                        let heading = -std::f32::consts::FRAC_PI_4
                            + (self.t * 0.55 + i as f32 * 0.6).sin() * 0.28;
                        let facing = crate::sim::math::Vec2::new(heading.cos(), heading.sin());
                        if is_guide_boss_model(entry.key) {
                            ui_alpha.circle(
                                icon_x,
                                icon_y,
                                21.0 * s,
                                linear_rgba([12, 22, 38], 245, 1.0),
                            );
                            if let Some(model_scale) =
                                crate::render::models3d::boss_model_preview_fit_scale(
                                    entry.key,
                                    17.0 * s,
                                )
                            {
                                drew_3d = draw_guide_model_preview(
                                    entry,
                                    ui_alpha,
                                    ui_add,
                                    [icon_x, icon_y - 2.0 * s],
                                    facing,
                                    model_scale,
                                    self.t,
                                    self.reduce_motion,
                                );
                            }
                        } else {
                            ui_alpha.circle(
                                icon_x,
                                icon_y,
                                20.0 * s,
                                linear_rgba([12, 22, 38], 245, 1.0),
                            );
                            if let Some(model_scale) =
                                crate::render::models3d::enemy_model_preview_fit_scale(
                                    entry.key,
                                    17.0 * s,
                                )
                            {
                                drew_3d = draw_guide_model_preview(
                                    entry,
                                    ui_alpha,
                                    ui_add,
                                    [icon_x, icon_y - 1.5 * s],
                                    facing,
                                    model_scale,
                                    self.t,
                                    self.reduce_motion,
                                );
                            }
                        }
                    }
                }
                if !drew_3d {
                    ui_alpha.circle(
                        icon_x,
                        icon_y,
                        18.0 * s,
                        linear_rgba([16, 30, 50], 245, 1.0),
                    );
                    ui_add.ring(
                        icon_x,
                        icon_y,
                        15.0 * s,
                        15.0 * s,
                        2.0,
                        linear_rgba(entry.accent, (140.0 + 70.0 * pulse) as u8, 1.3),
                    );
                    if self.tab == GuideTab::Enemies
                        && draw_enemy_guide_symbol(
                            entry.key,
                            icon_x,
                            icon_y,
                            s,
                            entry.accent,
                            ui_alpha,
                        )
                    {
                        // Extra enemy-guide entries use semantic symbols instead of letter codes.
                    } else if let Some(guide_icon) = IconId::from_guide_key(entry.key) {
                        // Replace legacy "MV"/"BS"/"CB"/"HG"/"DY"/"AR"/"RL"/"EV"/"MT" circles with 3D/SDF icons!
                        draw_icon(
                            guide_icon,
                            icon_x,
                            icon_y,
                            13.5 * s,
                            entry.accent,
                            1.0,
                            self.t + i as f32 * 0.5,
                            self.reduce_motion,
                            ui_alpha,
                            ui_add,
                        );
                    } else {
                        ui_alpha.circle(
                            icon_x,
                            icon_y,
                            12.0 * s,
                            linear_rgba(entry.accent, 225, 1.0),
                        );
                        ui_text.draw(
                            entry.icon,
                            FontId::Head,
                            pt_px(10.0, s, 8.5),
                            icon_x,
                            icon_y,
                            AlignX::Center,
                            AlignY::Center,
                            [255, 255, 255],
                            255,
                            true,
                        );
                    }
                }
            }

            let text_x = row_x + 60.0 * s;
            let max_tw = (row_w - 76.0 * s).max(120.0);
            ui_text.draw(
                &entry.name,
                FontId::Bold,
                pt_px(15.0, s, 11.0),
                text_x,
                y + l.row_h - 12.0 * s,
                AlignX::Left,
                AlignY::Top,
                TEXT,
                255,
                true,
            );
            let line1 = match self.tab {
                GuideTab::Systems => format!("About: {}  |  Tip: {}", entry.what, entry.deal),
                GuideTab::Powerups | GuideTab::Basics => {
                    format!("Effect: {}  |  Tip: {}", entry.what, entry.deal)
                }
                GuideTab::Enemies => format!("THREAT: {}", entry.what),
            };
            let p1 = pt_px(11.0, s, 9.0);
            ui_text.draw(
                fonts.fit_text(FontId::Regular, p1, &line1, max_tw),
                FontId::Regular,
                p1,
                text_x,
                y + l.row_h - 38.0 * s,
                AlignX::Left,
                AlignY::Top,
                [192, 208, 228],
                245,
                false,
            );
            let line2 = match self.tab {
                GuideTab::Enemies => format!("COUNTER: {}", entry.deal),
                _ => format!("Note: {}", entry.lore),
            };
            let p2 = pt_px(10.0, s, 8.5);
            ui_text.draw(
                fonts.fit_text(FontId::Regular, p2, &line2, max_tw),
                FontId::Regular,
                p2,
                text_x,
                y + l.row_h - 60.0 * s,
                AlignX::Left,
                AlignY::Top,
                if self.tab == GuideTab::Enemies {
                    [204, 219, 238]
                } else {
                    MUTED
                },
                if self.tab == GuideTab::Enemies {
                    245
                } else {
                    220
                },
                false,
            );
        }

        let nav_px = pt_px(13.0, s, 10.0);
        draw_button(ui_alpha, ui_text, l.btn_prev, &self.btn_prev, nav_px, s);
        draw_button(ui_alpha, ui_text, l.btn_next, &self.btn_next, nav_px, s);

        ui_text.draw(
            format!(
                "Page {}/{}   |   Left/Right to browse   |   {} entries",
                page + 1,
                total_pages,
                entries.len()
            ),
            FontId::Regular,
            pt_px(11.0, s, 9.0),
            l.cx + 70.0 * s,
            l.panel.y + 34.0 * s,
            AlignX::Center,
            AlignY::Center,
            MUTED,
            235,
            true,
        );
    }
}

struct GuideLayout {
    s: f32,
    cx: f32,
    panel: UiRect,
    btn_enemies: UiRect,
    btn_powerups: UiRect,
    btn_basics: UiRect,
    btn_systems: UiRect,
    btn_prev: UiRect,
    btn_next: UiRect,
    btn_back: UiRect,
    row_top: f32,
    row_h: f32,
    row_gap: f32,
    rows_per_page: usize,
}

// ---------------------------------------------------------------------------
// Pause Screen
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseAction {
    None,
    Resume,
    QuitToMenu,
}

pub struct PauseScreen {
    btn_resume: ButtonStyle,
    btn_quit: ButtonStyle,
    focus: usize,
    hovered_pos: [f32; 2],
    has_pointer: bool,
}

impl Default for PauseScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl PauseScreen {
    pub fn new() -> Self {
        Self {
            btn_resume: ButtonStyle::new("Resume", [60, 145, 195], ACCENT),
            btn_quit: ButtonStyle::new("Main Menu", [145, 70, 88], [215, 100, 120]),
            focus: 0,
            hovered_pos: [0.0, 0.0],
            has_pointer: false,
        }
    }

    pub fn open(&mut self) {
        self.focus = 0;
    }

    pub fn update(&mut self, dt: f32, view_w: u32, view_h: u32, reduce_motion: bool) {
        let (r_res, r_quit, _) = Self::rects(view_w, view_h);
        let [mx, my] = self.hovered_pos;
        self.btn_resume.focused = self.focus == 0;
        self.btn_quit.focused = self.focus == 1;
        self.btn_resume.update_hover(
            self.has_pointer && r_res.contains(mx, my),
            dt,
            reduce_motion,
        );
        self.btn_quit.update_hover(
            self.has_pointer && r_quit.contains(mx, my),
            dt,
            reduce_motion,
        );
    }

    pub fn on_mouse_move(&mut self, x: f32, y: f32) {
        self.hovered_pos = [x, y];
        self.has_pointer = true;
    }

    pub fn on_mouse_press(&mut self, x: f32, y: f32, view_w: u32, view_h: u32) -> PauseAction {
        let (r_res, r_quit, _) = Self::rects(view_w, view_h);
        if r_res.contains(x, y) {
            return PauseAction::Resume;
        }
        if r_quit.contains(x, y) {
            return PauseAction::QuitToMenu;
        }
        PauseAction::None
    }

    pub fn on_key(&mut self, move_vert: isize, activate: bool, esc: bool) -> PauseAction {
        if esc {
            return PauseAction::Resume;
        }
        if move_vert != 0 {
            self.focus = if self.focus == 0 { 1 } else { 0 };
        }
        if activate {
            return if self.focus == 0 {
                PauseAction::Resume
            } else {
                PauseAction::QuitToMenu
            };
        }
        PauseAction::None
    }

    fn rects(view_w: u32, view_h: u32) -> (UiRect, UiRect, f32) {
        let safe = ui_safe_rect(view_w, view_h);
        let s = ui_scale(view_w, view_h).min(safe.h / 280.0);
        let cx = safe.x + safe.w * 0.5;
        let cy = safe.y + safe.h * 0.48;
        let bw = (220.0 * s).min(safe.w * 0.72);
        let bh = 46.0 * s;
        let r_res = UiRect::new(cx - bw * 0.5, cy + 12.0 * s, bw, bh);
        let r_quit = UiRect::new(cx - bw * 0.5, cy - 48.0 * s, bw, bh);
        (r_res, r_quit, s)
    }

    pub fn draw(
        &self,
        ui_alpha: &mut SdfBatch,
        ui_add: &mut SdfBatch,
        ui_text: &mut TextBatch,
        view_w: u32,
        view_h: u32,
        reduce_motion: bool,
    ) {
        let (r_res, r_quit, s) = Self::rects(view_w, view_h);
        let w = view_w as f32;
        let h = view_h as f32;
        ui_alpha.panel(0.0, 0.0, w, h, 0.0, linear_rgba([4, 8, 16], 188, 1.0));

        let panel_w = (340.0 * s).min(w - 20.0 * s);
        let panel_h = 220.0 * s;
        let p = UiRect::new(
            r_res.x + r_res.w * 0.5 - panel_w * 0.5,
            r_quit.y - 26.0 * s,
            panel_w,
            panel_h,
        );
        draw_panel(ui_alpha, p, 12.0 * s, 1.8, PANEL, 230, ACCENT, 95, 8.0 * s);

        draw_icon(
            IconId::HudPause,
            w * 0.5 - 78.0 * s,
            r_res.y + r_res.h + 44.0 * s,
            11.5 * s,
            ACCENT,
            1.0,
            0.0,
            reduce_motion,
            ui_alpha,
            ui_add,
        );
        ui_text.draw_hdr(
            "PAUSED",
            FontId::Head,
            pt_px(28.0, s, 18.0),
            w * 0.5 + 10.0 * s,
            r_res.y + r_res.h + 44.0 * s,
            AlignX::Center,
            AlignY::Center,
            TEXT,
            1.05,
            true,
        );

        let bpx = pt_px(15.5, s, 11.0);
        draw_button(ui_alpha, ui_text, r_res, &self.btn_resume, bpx, s);
        draw_button(ui_alpha, ui_text, r_quit, &self.btn_quit, bpx, s);
        draw_icon(
            IconId::NavResume,
            r_res.x + 22.0 * s,
            r_res.y + r_res.h * 0.5,
            8.5 * s,
            [100, 220, 255],
            1.0,
            0.0,
            reduce_motion,
            ui_alpha,
            ui_add,
        );
        draw_icon(
            IconId::NavQuit,
            r_quit.x + 22.0 * s,
            r_quit.y + r_quit.h * 0.5,
            8.5 * s,
            [200, 70, 90],
            1.0,
            0.0,
            reduce_motion,
            ui_alpha,
            ui_add,
        );

        ui_text.draw(
            "ESC resume  |  UP/DOWN + ENTER choose",
            FontId::Regular,
            pt_px(10.5, s, 8.5),
            w * 0.5,
            r_quit.y - 16.0 * s,
            AlignX::Center,
            AlignY::Center,
            MUTED,
            210,
            false,
        );
    }
}

// ---------------------------------------------------------------------------
// Game Over Screen (Staged Cinematic Reveal + Held-Key Guard)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameOverAction {
    None,
    Retry,
    QuitToMenu,
}

pub struct GameOverScreen {
    pub score: i32,
    pub wave: i32,
    pub survived_s: f32,
    pub kills: i32,
    pub best_combo: f32,
    pub is_new_high: bool,
    pub rank: usize,
    pub points_to_next: Option<i32>,
    pub mutator_summary: String,
    pub daily_summary: String,
    pub daily_is_best: bool,
    pub save_notice: Option<&'static str>,
    /// Names of achievements and skins unlocked by this run.
    pub achievements: Vec<String>,
    /// Lines for the closest locked achievements, e.g. "Duke of Dash: 80 / 100".
    pub near: Vec<String>,

    reveal_t: f32,
    reveal_total: f32,
    key_guard_released: bool,
    final_hit: Option<(&'static str, i32)>,
    menu_selected: bool,
    btn_retry: ButtonStyle,
    btn_menu: ButtonStyle,
    hovered_pos: [f32; 2],
    has_pointer: bool,
}

impl Default for GameOverScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl GameOverScreen {
    pub fn new() -> Self {
        Self {
            score: 0,
            wave: 1,
            survived_s: 0.0,
            kills: 0,
            best_combo: 1.0,
            is_new_high: false,
            rank: 0,
            points_to_next: None,
            mutator_summary: String::new(),
            daily_summary: String::new(),
            daily_is_best: false,
            achievements: Vec::new(),
            save_notice: None,
            near: Vec::new(),
            reveal_t: 0.0,
            reveal_total: GAME_OVER_REVEAL_S.max(0.5),
            key_guard_released: false,
            final_hit: None,
            menu_selected: false,
            btn_retry: ButtonStyle::new("Try Again", [65, 165, 115], [95, 225, 155]),
            btn_menu: ButtonStyle::new("Main Menu", [90, 115, 155], ACCENT),
            hovered_pos: [0.0, 0.0],
            has_pointer: false,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn open(
        &mut self,
        score: i32,
        wave: i32,
        survived_s: f32,
        kills: i32,
        best_combo: f32,
        outcome: &SubmitOutcome,
        mutator_ids: &[String],
        daily_result: Option<&DailyResult>,
        unlocked: &[String],
        near: &[String],
        any_confirm_held: bool,
    ) {
        self.achievements = unlocked.to_vec();
        self.near = near.to_vec();
        self.score = score;
        self.wave = wave;
        self.survived_s = survived_s;
        self.kills = kills;
        self.best_combo = best_combo;
        self.save_notice = None;
        self.is_new_high = outcome.saved && outcome.is_new_best;
        self.rank = if outcome.saved { outcome.rank } else { 0 };
        self.points_to_next = outcome.points_to_next;
        self.reveal_t = 0.0;
        self.reveal_total = GAME_OVER_REVEAL_S.max(0.5);
        self.key_guard_released = !any_confirm_held;
        self.final_hit = None;
        self.select_menu(false);

        let names = mutator_names(mutator_ids);
        let mult = combined_score_multiplier(mutator_ids);
        let listed = if names.is_empty() {
            "none".to_string()
        } else {
            names.join(", ")
        };
        self.mutator_summary =
            format!("Mutators: {listed}   |   score {}", format_score_mult(mult));

        match daily_result {
            None => {
                self.daily_summary.clear();
                self.daily_is_best = false;
            }
            Some(dr) if dr.new_best => {
                self.daily_summary = format!(
                    "DAILY {}: NEW DAILY BEST {} (wave {})",
                    dr.date_iso,
                    format_score_commas(dr.best_score),
                    dr.best_wave
                );
                self.daily_is_best = true;
            }
            Some(dr) => {
                self.daily_summary = format!(
                    "DAILY {}: today's best {} (wave {}). This run ({}) did not beat it.",
                    dr.date_iso,
                    format_score_commas(dr.best_score),
                    dr.best_wave,
                    format_score_commas(dr.run_score)
                );
                self.daily_is_best = false;
            }
        }
    }

    pub fn update(
        &mut self,
        dt: f32,
        view_w: u32,
        view_h: u32,
        any_confirm_held: bool,
        reduce_motion: bool,
    ) {
        self.reveal_t += dt;
        if reduce_motion {
            self.reveal_t = self.reveal_total;
        }
        self.btn_retry.focused = !self.has_pointer && !self.menu_selected;
        self.btn_menu.focused = !self.has_pointer && self.menu_selected;
        if !any_confirm_held {
            self.key_guard_released = true;
        }
        let (r_retry, r_menu, s) = Self::btn_rects(view_w, view_h);
        let _ = s;
        let [mx, my] = self.hovered_pos;
        let btn_a = self.stage(0.62, 1.0);
        self.btn_retry.alpha = btn_a;
        self.btn_menu.alpha = btn_a;
        self.btn_retry.update_hover(
            self.has_pointer && r_retry.contains(mx, my),
            dt,
            reduce_motion,
        );
        self.btn_menu.update_hover(
            self.has_pointer && r_menu.contains(mx, my),
            dt,
            reduce_motion,
        );
    }

    pub fn on_mouse_move(&mut self, x: f32, y: f32) {
        self.hovered_pos = [x, y];
        self.has_pointer = true;
    }

    pub fn on_mouse_press(&self, x: f32, y: f32, view_w: u32, view_h: u32) -> GameOverAction {
        if self.stage(0.62, 1.0) < 0.25 {
            return GameOverAction::None;
        }
        let (r_retry, r_menu, _) = Self::btn_rects(view_w, view_h);
        if r_retry.contains(x, y) {
            return GameOverAction::Retry;
        }
        if r_menu.contains(x, y) {
            return GameOverAction::QuitToMenu;
        }
        GameOverAction::None
    }

    pub fn select_menu(&mut self, menu: bool) {
        self.has_pointer = false;
        self.menu_selected = menu;
    }

    pub fn set_final_hit(&mut self, events: &[crate::sim::state::SimEvent]) {
        use crate::sim::state::{DamageTarget, SimEvent};
        self.final_hit = events.iter().find_map(|event| match event {
            SimEvent::DamageResolved(hit) if hit.target == DamageTarget::Player && hit.killed => {
                Some((hit.source, hit.health_damage))
            }
            _ => None,
        });
    }

    pub fn on_confirm_key(&self) -> GameOverAction {
        if self.key_guard_released && self.reveal_t >= self.reveal_total * 0.62 {
            if self.menu_selected {
                GameOverAction::QuitToMenu
            } else {
                GameOverAction::Retry
            }
        } else {
            GameOverAction::None
        }
    }

    fn stage(&self, start: f32, end: f32) -> f32 {
        let p = (self.reveal_t / self.reveal_total).clamp(0.0, 1.0);
        ((p - start) / (end - start).max(1e-4)).clamp(0.0, 1.0)
    }

    fn btn_rects(view_w: u32, view_h: u32) -> (UiRect, UiRect, f32) {
        let safe = ui_safe_rect(view_w, view_h);
        let s = ui_scale(view_w, view_h).min(safe.h / 460.0);
        let cx = safe.x + safe.w * 0.5;
        let cy = safe.y + safe.h * 0.5 - 125.0 * s;
        let bw = (180.0 * s).min(safe.w * 0.42);
        let bh = 46.0 * s;
        let gap = 20.0 * s;
        let r_retry = UiRect::new(cx - bw - gap * 0.5, cy, bw, bh);
        let r_menu = UiRect::new(cx + gap * 0.5, cy, bw, bh);
        (r_retry, r_menu, s)
    }

    pub fn draw(
        &self,
        ui_alpha: &mut SdfBatch,
        ui_add: &mut SdfBatch,
        ui_text: &mut TextBatch,
        view_w: u32,
        view_h: u32,
        reduce_motion: bool,
    ) {
        let w = view_w as f32;
        let h = view_h as f32;
        let (r_retry, r_menu, s) = Self::btn_rects(view_w, view_h);
        let cx = w * 0.5;
        let cy = h * 0.5;
        let rise = if reduce_motion { 0.0 } else { 14.0 * s };

        let ov_a = self.stage(0.0, 0.28);
        ui_alpha.panel(
            0.0,
            0.0,
            w,
            h,
            0.0,
            linear_rgba([6, 8, 16], (216.0 * ov_a) as u8, 1.0),
        );

        // 1. Title
        let a_title = self.stage(0.08, 0.35);
        ui_text.draw_hdr(
            "GAME OVER",
            FontId::Head,
            pt_px(42.0, s, 26.0),
            cx,
            cy + 150.0 * s - (1.0 - a_title) * rise,
            AlignX::Center,
            AlignY::Center,
            [255, 110, 125],
            1.15 * a_title,
            true,
        );

        // 2. Wave reached + Score countup
        let a_score = self.stage(0.18, 0.50);
        let count_t = self.stage(0.22, 0.72);
        let shown_score = ((self.score as f32) * count_t).round() as i32;
        ui_text.draw(
            if let Some((source, damage)) = self.final_hit {
                format!(
                    "Wave {}   ·   {}   ·   {} hull damage",
                    self.wave, source, damage
                )
            } else {
                format!("Wave {} Reached", self.wave)
            },
            FontId::Bold,
            pt_px(17.0, s, 12.0),
            cx,
            cy + 102.0 * s - (1.0 - a_score) * rise,
            AlignX::Center,
            AlignY::Center,
            TEXT,
            (245.0 * a_score) as u8,
            true,
        );
        ui_text.draw_hdr(
            format!("Score: {}", format_score_commas(shown_score)),
            FontId::Head,
            pt_px(26.0, s, 17.0),
            cx,
            cy + 66.0 * s - (1.0 - a_score) * rise,
            AlignX::Center,
            AlignY::Center,
            GOLD,
            1.05 * a_score,
            true,
        );

        // 3. New High badge + Crown icon
        if self.is_new_high {
            let a_nh = self.stage(0.45, 0.75);
            let wob = if reduce_motion {
                0.0
            } else {
                4.0 * s * (self.reveal_t * 6.0).sin()
            };
            let crown_y = cy + 30.0 * s + wob - (1.0 - a_nh) * rise;
            draw_icon(
                IconId::HudNewHigh,
                cx - 94.0 * s,
                crown_y,
                10.5 * s,
                [255, 224, 100],
                a_nh,
                self.reveal_t,
                reduce_motion,
                ui_alpha,
                ui_add,
            );
            ui_text.draw_hdr(
                "NEW HIGH SCORE!",
                FontId::Head,
                pt_px(15.5, s, 11.5),
                cx + 8.0 * s,
                crown_y,
                AlignX::Center,
                AlignY::Center,
                [255, 224, 100],
                1.1 * a_nh,
                true,
            );
        }

        // 4. Stats row
        let a_stats = self.stage(0.38, 0.75);
        let total_sec = self.survived_s.max(0.0) as u32;
        let mins = total_sec / 60;
        let secs = total_sec % 60;
        let rank_txt = if self.rank == 0 {
            "Off board".to_string()
        } else if self.rank == 1 {
            if self.is_new_high {
                "NEW #1".to_string()
            } else {
                "#1".to_string()
            }
        } else {
            let pts = self.points_to_next.unwrap_or(1).max(1);
            format!("#{} ({} to next)", self.rank, format_score_commas(pts))
        };
        let stats_line = format!(
            "SURVIVED {mins}:{secs:02}   ·   KILLS {}   ·   BEST COMBO {:.1}x   ·   RANK {rank_txt}",
            format_score_commas(self.kills),
            self.best_combo
        );
        ui_text.draw(
            stats_line,
            FontId::Bold,
            pt_px(12.5, s, 9.5),
            cx,
            cy - 10.0 * s - (1.0 - a_stats) * rise,
            AlignX::Center,
            AlignY::Center,
            if self.rank == 1 && self.is_new_high {
                GOLD
            } else {
                [205, 222, 245]
            },
            (245.0 * a_stats) as u8,
            true,
        );

        if let Some((source, _)) = self.final_hit {
            let tip = match source {
                "tank death blast" | "volatile elite blast" => {
                    "Back away before the final shot to avoid the blast."
                }
                "boss contact" | "enemy contact" | "boost ram contact" => {
                    "Dash across the attack path before the ships collide."
                }
                "enemy laser" | "thunder line" | "phalanx spear" => {
                    "Cross the warning line as soon as the aim locks."
                }
                "abyss cage" => "Fire through the cage or break it with a charged Ultra.",
                "eclipse totality" => "Steer against the pull and stay in the bright wedge.",
                "enemy projectile" => "Strafe across incoming fire. Dash through tight volleys.",
                _ => "Leave the marked area before impact. Save a dash for the exit.",
            };
            ui_text.draw(
                tip,
                FontId::Bold,
                pt_px(12.0, s, 9.0),
                cx,
                cy - 34.0 * s - (1.0 - a_stats) * rise,
                AlignX::Center,
                AlignY::Center,
                ACCENT,
                (245.0 * a_stats) as u8,
                true,
            );
        }

        // 5. Daily & Mutators
        let a_meta = self.stage(0.50, 0.85);
        if !self.daily_summary.is_empty() {
            ui_text.draw(
                &self.daily_summary,
                FontId::Bold,
                pt_px(11.5, s, 9.5),
                cx,
                cy - 52.0 * s - (1.0 - a_meta) * rise,
                AlignX::Center,
                AlignY::Center,
                if self.daily_is_best { GOLD } else { MUTED },
                (235.0 * a_meta) as u8,
                true,
            );
        }
        if self.daily_summary.is_empty() {
            ui_text.draw(
                &self.mutator_summary,
                FontId::Regular,
                pt_px(11.0, s, 9.0),
                cx,
                cy - 55.0 * s - (1.0 - a_meta) * rise,
                AlignX::Center,
                AlignY::Center,
                MUTED,
                (220.0 * a_meta) as u8,
                true,
            );
        }

        // 5b. Achievements: unlocked by this run, then the closest locked ones
        let a_ach = self.stage(0.56, 0.90);
        let ach_dy = (1.0 - a_ach) * rise;
        let text_max_w = (w - 40.0 * s).max(200.0);
        if !self.achievements.is_empty() {
            let ach_px = pt_px(12.0, s, 9.5);
            let line = fit_names_line("UNLOCKED: ", &self.achievements, ach_px, text_max_w);
            ui_text.draw(
                line,
                FontId::Bold,
                ach_px,
                cx,
                cy - 150.0 * s - ach_dy,
                AlignX::Center,
                AlignY::Center,
                GOLD,
                (245.0 * a_ach) as u8,
                true,
            );
        }
        if let Some(notice) = self.save_notice {
            ui_text.draw(
                notice,
                FontId::Bold,
                pt_px(12.0, s, 9.5),
                cx,
                cy - 176.0 * s - ach_dy,
                AlignX::Center,
                AlignY::Center,
                [255, 180, 120],
                (250.0 * a_ach) as u8,
                true,
            );
        }
        for (i, line) in self.near.iter().take(2).enumerate() {
            let near_px = pt_px(11.0, s, 9.0);
            ui_text.draw(
                fit_line_to_width(&format!("Almost there: {line}"), near_px, text_max_w, true),
                FontId::Regular,
                near_px,
                cx,
                cy - (176.0 + 20.0 * i as f32) * s - ach_dy,
                AlignX::Center,
                AlignY::Center,
                MUTED,
                (220.0 * a_ach) as u8,
                true,
            );
        }

        // 6. Action Buttons
        let a_btn = self.stage(0.62, 1.0);
        let btn_dy = if reduce_motion {
            0.0
        } else {
            -(1.0 - a_btn) * rise
        };
        let rr = UiRect::new(r_retry.x, r_retry.y + btn_dy, r_retry.w, r_retry.h);
        let rm = UiRect::new(r_menu.x, r_menu.y + btn_dy, r_menu.w, r_menu.h);
        let bpx = pt_px(15.5, s, 11.5);
        draw_button(ui_alpha, ui_text, rr, &self.btn_retry, bpx, s);
        draw_button(ui_alpha, ui_text, rm, &self.btn_menu, bpx, s);
        draw_icon(
            IconId::NavRetry,
            rr.x + 22.0 * s,
            rr.y + rr.h * 0.5,
            8.5 * s,
            SUCCESS,
            a_btn,
            self.reveal_t,
            reduce_motion,
            ui_alpha,
            ui_add,
        );
        draw_icon(
            IconId::NavBack,
            rm.x + 22.0 * s,
            rm.y + rm.h * 0.5,
            8.5 * s,
            ACCENT,
            a_btn,
            self.reveal_t,
            reduce_motion,
            ui_alpha,
            ui_add,
        );

        let _ = TAU;
    }
}

/// Rough text width estimate: UI glyphs average about 0.6 em (bold a little more).
fn estimate_text_w(text: &str, px: f32, bold: bool) -> f32 {
    let em = if bold { 0.62 } else { 0.56 };
    text.chars().count() as f32 * px * em
}

/// Shortens `text` with an ellipsis so its estimated width fits `max_w`.
fn fit_line_to_width(text: &str, px: f32, max_w: f32, bold: bool) -> String {
    if estimate_text_w(text, px, bold) <= max_w {
        return text.to_string();
    }
    let per_char = (px * if bold { 0.62 } else { 0.56 }).max(1.0);
    let keep = ((max_w / per_char).floor() as usize).saturating_sub(3);
    let mut out: String = text.chars().take(keep).collect();
    out.push_str("...");
    out
}

/// "prefix name1, name2 (+N more)" with as many names as fit. Names are dropped from the end
/// (never cut mid-name) and the "+N more" count says how many were left out.
fn fit_names_line(prefix: &str, names: &[String], px: f32, max_w: f32) -> String {
    for k in (1..=names.len()).rev() {
        let more = names.len() - k;
        let joined = names[..k].join(", ");
        let line = if more > 0 {
            format!("{prefix}{joined} (+{more} more)")
        } else {
            format!("{prefix}{joined}")
        };
        if estimate_text_w(&line, px, true) <= max_w {
            return line;
        }
    }
    // Even one name is too wide: shorten it rather than dropping it.
    fit_line_to_width(
        &format!(
            "{prefix}{}",
            names.first().map(String::as_str).unwrap_or("")
        ),
        px,
        max_w,
        true,
    )
}

#[cfg(test)]
mod guide_tests {
    use super::*;

    #[test]
    fn every_regular_and_boss_dossier_has_its_matching_3d_preview() {
        let entries = GuideScreen::enemy_entries(false);
        for key in GUIDE_REGULAR_MODEL_KEYS
            .iter()
            .chain(GUIDE_BOSS_MODEL_KEYS.iter())
        {
            let matches: Vec<_> = entries.iter().filter(|entry| entry.key == *key).collect();
            assert_eq!(matches.len(), 1, "guide roster should contain {key} once");

            let mut alpha = SdfBatch::default();
            let mut additive = SdfBatch::default();
            let drawn = draw_guide_model_preview(
                matches[0],
                &mut alpha,
                &mut additive,
                [64.0, 64.0],
                crate::sim::math::Vec2::new(1.0, 0.0),
                0.75,
                1.25,
                true,
            );
            assert!(drawn, "guide key {key} must dispatch to its real model");
            assert!(
                !alpha.instances.is_empty() || !additive.instances.is_empty(),
                "guide key {key} must produce visible model geometry"
            );
        }
    }

    #[test]
    fn every_enemy_preview_has_cached_fits_for_guide_and_spotlight_frames() {
        for key in GUIDE_REGULAR_MODEL_KEYS {
            for radius in [17.0, 32.0] {
                let scale = crate::render::models3d::enemy_model_preview_fit_scale(key, radius)
                    .unwrap_or_else(|| panic!("missing regular preview fit for {key}"));
                assert!(
                    scale.is_finite() && scale > 0.0,
                    "invalid fit for {key} at radius {radius}"
                );
            }
        }
        for key in GUIDE_BOSS_MODEL_KEYS {
            for radius in [17.0, 32.0] {
                let scale = crate::render::models3d::boss_model_preview_fit_scale(key, radius)
                    .unwrap_or_else(|| panic!("missing boss preview fit for {key}"));
                assert!(
                    scale.is_finite() && scale > 0.0,
                    "invalid fit for {key} at radius {radius}"
                );
            }
        }
    }

    #[test]
    fn non_hull_enemy_dossiers_use_semantic_symbols_not_letter_fallbacks() {
        let keys = [
            "boss_personas",
            "boss_rage",
            "volatile",
            "swift",
            "shielded",
            "splitter",
            "reflector",
            "mender",
            "warden",
        ];
        for key in keys {
            let mut icon = SdfBatch::default();
            assert!(draw_enemy_guide_symbol(
                key,
                32.0,
                32.0,
                1.0,
                [140, 210, 255],
                &mut icon
            ));
            assert!(
                !icon.instances.is_empty(),
                "{key} must draw a semantic badge"
            );
        }
    }

    #[test]
    fn main_menu_spotlight_cycles_only_through_real_enemy_hulls() {
        let menu = MenuScreen::new();
        assert_eq!(menu.spotlight_entries.len(), 19);
        assert!(menu
            .spotlight_entries
            .iter()
            .all(|entry| is_guide_enemy_model(entry.key)));
    }

    #[test]
    fn main_menu_spotlight_stays_inside_view_and_clear_of_actions() {
        let menu = MenuScreen::new();
        for (width, height) in [(820, 500), (980, 620), (1280, 720), (1920, 1080)] {
            let layout = menu.layout(width, height);
            let Some(card) = layout.spotlight_rect else {
                panic!("expected spotlight at {width}x{height}");
            };
            assert!(card.x >= 0.0 && card.y >= 0.0);
            assert!(card.x + card.w <= width as f32);
            assert!(card.y + card.h <= height as f32);
            let action_right = layout
                .btn_rects
                .iter()
                .map(|button| button.x + button.w)
                .fold(0.0_f32, f32::max);
            assert!(
                card.x > action_right,
                "spotlight overlaps actions at {width}x{height}"
            );
        }
        assert!(menu.layout(800, 720).spotlight_rect.is_none());
    }

    #[test]
    fn guide_model_animation_respects_reduced_motion() {
        let mut guide = GuideScreen::new();
        guide.update(0.5, 1280, 720, true);
        assert!(guide.reduce_motion);
        assert_eq!(guide.t, 0.0);

        guide.update(0.5, 1280, 720, false);
        assert!(!guide.reduce_motion);
        assert!(guide.t > 0.0);
    }

    #[test]
    fn tank_egg_sac_and_origin_nexus_dossiers_match_current_source_mechanics() {
        let entries = GuideScreen::enemy_entries(false);
        let tank = entries.iter().find(|entry| entry.key == "tank").unwrap();
        assert!(!tank.what.contains("Armored Surge"));
        assert!(!tank.deal.contains("40%-HP"));
        assert!(tank.what.contains("marks a long cannon lane"));

        let egg = entries.iter().find(|entry| entry.key == "egg_sac").unwrap();
        assert!(egg.what.contains("up to three"));
        assert!(egg.what.contains("spawn cap"));

        let nexus = entries
            .iter()
            .find(|entry| entry.key == "boss_womb_core")
            .unwrap();
        assert!(nexus.what.contains("a point ahead of the boss"));
        assert!(!nexus.what.contains("zone between ships"));
    }

    #[test]
    fn basics_systems_and_mutator_guide_entries_resolve_to_semantic_icons() {
        let mut entries = GuideScreen::basics_entries();
        entries.extend(GuideScreen::systems_entries());

        let expected_keys = [
            "move",
            "boost",
            "combo",
            "hangar",
            "daily",
            "arena_shapes",
            "run_relics",
            "events",
        ];
        for key in expected_keys
            .iter()
            .copied()
            .chain(MUTATORS.iter().map(|m| m.id))
        {
            assert!(
                entries.iter().any(|entry| entry.key == key),
                "missing guide entry for {key}"
            );
            let icon_id = crate::render::icons::IconId::from_guide_key(key)
                .unwrap_or_else(|| panic!("guide key {key} must map to an IconId"));
            let mut alpha = SdfBatch::default();
            let mut add = SdfBatch::default();
            crate::render::icons::draw_icon(
                icon_id, 40.0, 40.0, 18.0, ACCENT, 1.0, 0.5, false, &mut alpha, &mut add,
            );
            assert!(
                !alpha.instances.is_empty() || !add.instances.is_empty(),
                "guide key {key} icon {icon_id:?} must emit geometry instead of text fallback"
            );
        }
    }
}
