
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
use crate::sim::mutations::{
    level_effect, max_stacks, mutation_def, Rarity, CORES, EVOLUTIONS, MUTATIONS,
};
use crate::sim::mutators::{
    combined_score_multiplier, format_score_mult, mutator_by_id, mutator_names, toggle_selection,
    MUTATORS,
};
use crate::sim::power::{
    StatSheet, AEGIS_SECONDS, BOSS_HIT_CAP, CORE_MAX_RANK, DATACORE_LEVEL_FRAC, LEVEL_DAMAGE,
    LEVEL_HULL, MASTERY_DAMAGE, SURGE_DAMAGE, SURGE_FIRE, SURGE_SECONDS, SURGE_SPEED,
};
use crate::sim::skins::{get_skin, SkinDef, SKINS};
use crate::sim::state::SimState;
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
    /// Lifetime Stardust shown in the top-right corner; set by the caller before drawing.
    stardust: i32,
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
            stardust: 0,
        }
    }

    /// Stardust balance to show on the main menu.
    pub fn set_stardust(&mut self, stardust: i32) {
        self.stardust = stardust.max(0);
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
        // Left-aligned column: title, daily line, then the action stack.
        let left = (w * 0.055).clamp(28.0 * s, 72.0 * s);
        let title_y = h - 84.0 * s;

        // PLAY is the hero; the rest step down in size and weight.
        let specs: [(f32, f32); 6] = [
            (300.0, 60.0),
            (250.0, 40.0),
            (250.0, 40.0),
            (250.0, 40.0),
            (250.0, 40.0),
            (190.0, 32.0),
        ];
        let gaps = [12.0, 9.0, 9.0, 9.0, 9.0];
        let mut y = title_y - 100.0 * s;
        let mut btn_rects = Vec::with_capacity(self.buttons.len());
        for (i, (bw, bh)) in specs.iter().enumerate().take(self.buttons.len()) {
            let bw = (bw * s).min(w * 0.30);
            let bh = bh * s;
            btn_rects.push(UiRect::new(left, y - bh, bw, bh));
            y -= bh + gaps.get(i).copied().unwrap_or(0.0) * s;
        }

        // Bottom-left: run mutator chips in a 3-column grid, sized to leave room for the cards.
        let show_cards = logical_w >= 820.0 && logical_h >= 500.0;
        let card_w = ((w * 0.40 - 12.0 * s) * 0.5).clamp(180.0 * s, 230.0 * s);
        let card_h = 124.0 * s;
        let card_gap = 12.0 * s;
        let cards_left = w - left - (card_w * 2.0 + card_gap);
        let chip_h = 20.0 * s;
        let row_gap = 5.0 * s;
        let col_gap = 6.0 * s;
        let chip_right = if show_cards { cards_left - 24.0 * s } else { w - left };
        // Five columns keep the grid to two rows when the column has room; otherwise four.
        let avail = chip_right - left;
        let cols = if avail >= (5.0 * 100.0 + 4.0 * 6.0) * s { 5 } else { 4 };
        let chip_w = ((avail - col_gap * (cols as f32 - 1.0)) / cols as f32).clamp(96.0 * s, 150.0 * s);
        let mut_top = 92.0 * s;
        let mut mut_rects = Vec::with_capacity(MUTATORS.len());
        for i in 0..MUTATORS.len() {
            let r = i / cols;
            let c = i % cols;
            mut_rects.push(UiRect::new(
                left + (c as f32) * (chip_w + col_gap),
                mut_top - (r as f32 + 1.0) * chip_h - (r as f32) * row_gap,
                chip_w,
                chip_h,
            ));
        }

        MenuLayout {
            s,
            cx: w * 0.5,
            left,
            title_y,
            btn_rects,
            mut_rects,
            mut_y: mut_top,
            spotlight_rect: if show_cards {
                Some(UiRect::new(cards_left + card_w + card_gap, 14.0 * s, card_w, card_h))
            } else {
                None
            },
            ship_rect: if show_cards {
                Some(UiRect::new(cards_left, 14.0 * s, card_w, card_h))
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
            left: cx,
            title_y: safe.y + safe.h * 0.60,
            btn_rects,
            mut_rects,
            mut_y: top_mut_y,
            spotlight_rect: None,
            ship_rect: None,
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

        let daily_name = mutator_display_name(daily_mut_id);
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
        let left = l.left;
        let right = w - left;

        // Title: PLOUTO with a light sweep across it, then the subtitle and a rule.
        let title_px = pt_px(54.0, s, 32.0);
        let title_a = (self.intro_t * 3.0).clamp(0.0, 1.0);
        let (title_w, _) = fonts.measure(FontId::Head, title_px, "PLOUTO");
        if !reduce_motion {
            let period = 3.6;
            let p = (self.t % period) / period;
            let sweep_x = left - 60.0 * s + p * (title_w + 120.0 * s);
            ui_add.glow(sweep_x, l.title_y, 70.0 * s, 2.4, linear_rgba([150, 210, 255], (70.0 * title_a) as u8, 1.4));
        }
        let pulse = if reduce_motion {
            0.5
        } else {
            0.5 + 0.5 * (self.t * 2.2).sin()
        };
        let title_col = mix_rgb([210, 232, 255], [255, 255, 255], 0.35 + 0.45 * pulse);
        ui_text.draw_hdr(
            "PLOUTO",
            FontId::Head,
            title_px,
            left,
            l.title_y,
            AlignX::Left,
            AlignY::Center,
            title_col,
            1.2 * title_a,
            true,
        );
        ui_text.draw(
            "STELLAR SURVIVAL",
            FontId::Bold,
            pt_px(12.5, s, 9.5),
            left + 2.0 * s,
            l.title_y - 38.0 * s,
            AlignX::Left,
            AlignY::Center,
            mix_rgb(ACCENT, TEXT, 0.4),
            (235.0 * title_a) as u8,
            true,
        );
        ui_add.line(
            left,
            l.title_y - 54.0 * s,
            left + 290.0 * s,
            l.title_y - 54.0 * s,
            1.6,
            linear_rgba(ACCENT, (120.0 * title_a) as u8, 1.4),
        );

        // Daily line under the rule: the mutator shows its display name.
        let daily_def = mutator_by_id(daily_mut_id);
        let daily_name = mutator_display_name(daily_mut_id);
        let daily_mult = daily_def
            .map(|m| format_score_mult(m.score_mult))
            .unwrap_or_else(|| "x1.00".to_string());
        let current_daily_record = daily_entry.filter(|entry| {
            entry.rules_version == Some(crate::sim::replay::SIMULATION_RULES_VERSION)
                && entry.seed == daily_seed(daily_date).ok()
                && entry.mutators.len() == 1
                && entry.mutators[0] == daily_mut_id
        });
        let daily_status = match (daily_entry, current_daily_record) {
            (Some(entry), Some(_)) => format!("Best {} (W{})", format_score_commas(entry.score), entry.wave),
            (Some(entry), None) => format!("Prior best {} (W{})", format_score_commas(entry.score), entry.wave),
            (None, _) => "No attempt today".to_string(),
        };
        let daily_line = format!(
            "UTC Daily {daily_date}  ·  {}  ·  {}  ·  {daily_name} {daily_mult}  ·  {daily_status}",
            DAILY_DIFFICULTY.to_ascii_uppercase(),
            DAILY_MAP_TYPE.to_ascii_uppercase(),
        );
        ui_text.draw(
            fonts.fit_text(FontId::Regular, pt_px(11.0, s, 9.5), &daily_line, right - left),
            FontId::Regular,
            pt_px(11.0, s, 9.5),
            left + 2.0 * s,
            l.title_y - 72.0 * s,
            AlignX::Left,
            AlignY::Center,
            [185, 208, 248],
            (230.0 * title_a) as u8,
            true,
        );

        // Action stack: PLAY is a filled hero with a pulsing edge, the rest are translucent.
        let nav_icons = [
            (IconId::NavPlay, [95, 185, 255]),
            (IconId::NavDaily, [150, 150, 255]),
            (IconId::NavHangar, [115, 185, 235]),
            (IconId::NavSettings, [115, 165, 220]),
            (IconId::NavGuide, [110, 170, 210]),
            (IconId::NavQuit, [200, 70, 90]),
        ];
        for (i, b) in self.buttons.iter().enumerate() {
            let eased = menu_button_progress(self.intro_t, i, reduce_motion);
            let mut entry_style = b.clone();
            entry_style.alpha *= eased;
            let rect = menu_button_entry_rect(l.btn_rects[i], s, self.intro_t, i, reduce_motion);
            let hero = i == 0;
            let quit = i == self.buttons.len() - 1;
            let font_px = if hero {
                pt_px(17.0, s, 13.0)
            } else if quit {
                pt_px(11.5, s, 9.5)
            } else {
                pt_px(13.5, s, 10.5)
            };
            draw_menu_button(ui_alpha, ui_add, ui_text, rect, &entry_style, hero, quit, pulse, s, font_px, reduce_motion);
            if let Some(&(icon_id, tint)) = nav_icons.get(i) {
                let icon_r = if hero { 9.0 * s } else if quit { 6.5 * s } else { 7.8 * s };
                draw_icon(
                    icon_id,
                    rect.x + (if hero { 26.0 } else { 22.0 }) * s,
                    rect.y + rect.h * 0.5,
                    icon_r,
                    tint,
                    eased,
                    self.t,
                    reduce_motion,
                    ui_alpha,
                    ui_add,
                );
            }
        }

        // Ship and enemy cards along the bottom right, both translucent.
        if let Some(ship) = l.ship_rect {
            let glow = self.skin.palette.glow;
            draw_panel(ui_alpha, ship, 12.0 * s, 1.1 * s, [8, 18, 30], 170, glow, 90, 5.0 * s);
            ui_text.draw(
                "YOUR SHIP",
                FontId::Bold,
                pt_px(10.5, s, 8.5),
                ship.x + 14.0 * s,
                ship.y + ship.h - 16.0 * s,
                AlignX::Left,
                AlignY::Center,
                ACCENT,
                245,
                true,
            );
            let px = ship.x + 42.0 * s;
            let py = ship.y + ship.h * 0.5 - 6.0 * s;
            ui_alpha.circle(px, py, 27.0 * s, linear_rgba([9, 20, 34], 235, 1.0));
            ui_add.ring(px, py, 26.0 * s, 26.0 * s, 1.4 * s, linear_rgba(glow, 150, 1.25));
            crate::render::player_art::draw_character_preview(
                ui_alpha,
                ui_add,
                px,
                py,
                1.0 * s,
                self.t,
                true,
                false,
                &self.skin.palette,
            );
            let text_x = ship.x + 80.0 * s;
            let text_w = ship.w - 92.0 * s;
            ui_text.draw(
                fonts.fit_text(FontId::Bold, pt_px(13.0, s, 10.0), self.skin.name, text_w),
                FontId::Bold,
                pt_px(13.0, s, 10.0),
                text_x,
                ship.y + ship.h - 44.0 * s,
                AlignX::Left,
                AlignY::Center,
                TEXT,
                250,
                true,
            );
            let mode = if self.auto_fire {
                "Auto-fire"
            } else {
                "Manual fire"
            };
            let detail_px = pt_px(10.5, s, 8.5);
            for (i, line) in [format!("{} arena", self.arena), mode.to_string()].iter().enumerate() {
                ui_text.draw(
                    fonts.fit_text(FontId::Regular, detail_px, line, text_w),
                    FontId::Regular,
                    detail_px,
                    text_x,
                    ship.y + ship.h - (64.0 + i as f32 * 16.0) * s,
                    AlignX::Left,
                    AlignY::Center,
                    [198, 213, 232],
                    245,
                    true,
                );
            }
            let hint = match self.input_device {
                InputDevice::KeyboardMouse => "F in a run toggles auto-fire",
                InputDevice::Touch => "Tap AUTO or MANUAL to switch fire mode",
                InputDevice::Gamepad => "Right stick aims and fires",
            };
            ui_text.draw(
                fonts.fit_text(FontId::Regular, pt_px(9.5, s, 8.0), hint, ship.w - 28.0 * s),
                FontId::Regular,
                pt_px(9.5, s, 8.0),
                ship.x + 14.0 * s,
                ship.y + 14.0 * s,
                AlignX::Left,
                AlignY::Center,
                MUTED,
                225,
                true,
            );
        }
        if let Some(brief) = l.spotlight_rect {
            draw_panel(ui_alpha, brief, 12.0 * s, 1.1 * s, [8, 18, 30], 170, [80, 160, 210], 90, 5.0 * s);
            ui_text.draw(
                "ENEMY SPOTLIGHT",
                FontId::Bold,
                pt_px(10.5, s, 8.5),
                brief.x + 14.0 * s,
                brief.y + brief.h - 16.0 * s,
                AlignX::Left,
                AlignY::Center,
                ACCENT,
                245,
                true,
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
            if let Some(entry) = spotlight {
                let model_center = [brief.x + 42.0 * s, brief.y + brief.h * 0.5 - 6.0 * s];
                ui_alpha.circle(model_center[0], model_center[1], 27.0 * s, linear_rgba([9, 20, 34], 235, 1.0));
                ui_add.ring(model_center[0], model_center[1], 26.0 * s, 26.0 * s, 1.4 * s, linear_rgba(entry.accent, 150, 1.25));
                let heading = -std::f32::consts::FRAC_PI_4
                    + if reduce_motion {
                        0.0
                    } else {
                        (self.t * 0.32).sin() * 0.22
                    };
                let facing = crate::sim::math::Vec2::new(heading.cos(), heading.sin());
                let model_scale = if is_guide_boss_model(entry.key) {
                    crate::render::models3d::boss_model_preview_fit_scale(entry.key, 24.0 * s)
                } else {
                    crate::render::models3d::enemy_model_preview_fit_scale(entry.key, 24.0 * s)
                };
                if let Some(model_scale) = model_scale {
                    let _model_drawn = draw_guide_model_preview(
                        entry,
                        ui_alpha,
                        ui_add,
                        model_center,
                        facing,
                        model_scale,
                        self.t,
                        reduce_motion,
                    );
                }
                let text_x = brief.x + 80.0 * s;
                let text_w = brief.w - 92.0 * s;
                ui_text.draw(
                    fonts.fit_text(
                        FontId::Bold,
                        pt_px(13.0, s, 10.0),
                        entry.name.trim_start_matches("Boss: "),
                        text_w,
                    ),
                    FontId::Bold,
                    pt_px(13.0, s, 10.0),
                    text_x,
                    brief.y + brief.h - 44.0 * s,
                    AlignX::Left,
                    AlignY::Center,
                    TEXT,
                    250,
                    true,
                );
                let brief_px = pt_px(10.0, s, 8.0);
                let tip = spotlight_tip(entry.key);
                for (i, line) in fonts
                    .wrap_lines(FontId::Regular, brief_px, tip, text_w)
                    .iter()
                    .take(3)
                    .enumerate()
                {
                    ui_text.draw(
                        line,
                        FontId::Regular,
                        brief_px,
                        text_x,
                        brief.y + brief.h - (64.0 + i as f32 * 14.0) * s,
                        AlignX::Left,
                        AlignY::Center,
                        [198, 213, 232],
                        245,
                        true,
                    );
                }
            } else {
                ui_text.draw(
                    "Enemy dossiers are unavailable.",
                    FontId::Regular,
                    pt_px(10.0, s, 8.0),
                    brief.x + 14.0 * s,
                    brief.y + brief.h * 0.5,
                    AlignX::Left,
                    AlignY::Center,
                    MUTED,
                    220,
                    true,
                );
            }
        }

        // Run mutators: heading with the combined multiplier, then the chip grid.
        let mult = combined_score_multiplier(selected_mutators);
        let heading_px = pt_px(11.5, s, 9.5);
        let heading = "RUN MUTATORS";
        let (heading_w, _) = fonts.measure(FontId::Bold, heading_px, heading);
        let heading_y = l.mut_y + 14.0 * s;
        ui_text.draw(
            heading,
            FontId::Bold,
            heading_px,
            left + 2.0 * s,
            heading_y,
            AlignX::Left,
            AlignY::Center,
            ACCENT,
            245,
            true,
        );
        let total_txt = if selected_mutators.is_empty() {
            "No modifiers".to_string()
        } else {
            format!("Total score {}", format_score_mult(mult))
        };
        ui_text.draw(
            total_txt,
            FontId::Bold,
            heading_px,
            left + 2.0 * s + heading_w + 12.0 * s,
            heading_y,
            AlignX::Left,
            AlignY::Center,
            if selected_mutators.is_empty() { MUTED } else { mix_rgb(GOLD, TEXT, 0.35) },
            235,
            true,
        );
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
                        chip_rect.x + 13.0 * s,
                        chip_rect.y + chip_rect.h * 0.5,
                        6.5 * s,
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

        // Tooltip for the hovered or focused modifier, above the heading.
        if let Some(idx) = self.hovered_mutator.or(self.focused_mutator) {
            let m = &MUTATORS[idx];
            let info_txt = format!("{}  ·  {}", format_score_mult(m.score_mult), m.description);
            let info_w = l.mut_rects.last().map_or(320.0 * s, |r| r.x + r.w - left);
            ui_text.draw(
                fonts.fit_text(FontId::Regular, pt_px(10.5, s, 8.5), &info_txt, info_w.max(160.0 * s)),
                FontId::Regular,
                pt_px(10.5, s, 8.5),
                left + 2.0 * s,
                l.mut_y + 30.0 * s,
                AlignX::Left,
                AlignY::Center,
                mix_rgb(GOLD, TEXT, 0.35),
                240,
                true,
            );
        }

        // Best score and Stardust in the top-right corner.
        let best_px = pt_px(12.0, s, 9.5);
        let diff_title = match difficulty {
            "easy" => "Easy",
            "hard" => "Hard",
            _ => "Normal",
        };
        if best_score > 0 {
            ui_text.draw(
                format!("Best Score ({diff_title}): {}", format_score_commas(best_score)),
                FontId::Bold,
                best_px,
                right,
                h - 22.0 * s,
                AlignX::Right,
                AlignY::Center,
                GOLD,
                235,
                true,
            );
        }
        ui_text.draw(
            format!("Stardust  {}", format_score_commas(self.stardust)),
            FontId::Bold,
            best_px,
            right,
            h - 42.0 * s,
            AlignX::Right,
            AlignY::Center,
            [150, 225, 255],
            235,
            true,
        );
    }
}

/// Main-menu button. PLAY (`hero`) is a filled accent button with a pulsing edge; the others are
/// translucent glass, and the quit button is the smallest and tinted red.
#[allow(clippy::too_many_arguments)]
fn draw_menu_button(
    sdf: &mut SdfBatch,
    add: &mut SdfBatch,
    text: &mut TextBatch,
    rect: UiRect,
    btn: &ButtonStyle,
    hero: bool,
    quit: bool,
    pulse: f32,
    s: f32,
    font_px: f32,
    reduce_motion: bool,
) {
    if btn.alpha <= 0.01 {
        return;
    }
    let a = btn.alpha;
    let lit = btn.hover_t.clamp(0.0, 1.0).max(if btn.focused || btn.selected { 1.0 } else { 0.0 });
    let corner = if hero { 12.0 * s } else { 8.0 * s };
    if hero {
        let fill = mix_rgb([38, 104, 176], [70, 150, 230], lit);
        draw_panel(sdf, rect, corner, 1.6 * s, fill, (238.0 * a) as u8, [170, 225, 255], ((150.0 + 80.0 * pulse) * a) as u8, 4.0 * s);
        let glow_a = if reduce_motion { 60.0 } else { 40.0 + 110.0 * pulse };
        add.panel_outline(
            rect.x - 3.0 * s,
            rect.y - 3.0 * s,
            rect.w + 6.0 * s,
            rect.h + 6.0 * s,
            corner + 3.0 * s,
            2.0 * s,
            linear_rgba([110, 195, 255], (glow_a * a) as u8, 1.2),
        );
    } else if quit {
        let fill = mix_rgb([52, 24, 34], [92, 36, 50], lit);
        draw_panel(sdf, rect, corner, 1.0 * s, fill, (170.0 * a) as u8, [200, 90, 110], ((110.0 + 60.0 * lit) * a) as u8, 0.0);
    } else {
        let fill = mix_rgb([14, 26, 44], [36, 70, 110], lit);
        let edge = mix_rgb([74, 118, 168], ACCENT, lit);
        draw_panel(sdf, rect, corner, 1.2 * s, fill, ((168.0 + 40.0 * lit) * a) as u8, edge, ((110.0 + 100.0 * lit) * a) as u8, 0.0);
    }
    if btn.focused {
        add.panel_outline(
            rect.x - 3.0 * s,
            rect.y - 3.0 * s,
            rect.w + 6.0 * s,
            rect.h + 6.0 * s,
            corner + 3.0 * s,
            2.0 * s,
            linear_rgba(ACCENT, (230.0 * a) as u8, 1.3),
        );
    }
    let bar = mix_rgb(btn.hover_col, [255, 255, 255], 0.25);
    sdf.panel(
        rect.x + 14.0 * s,
        rect.y + 3.0 * s,
        rect.w - 28.0 * s,
        2.0 * s,
        1.0,
        linear_rgba(bar, ((90.0 + 90.0 * lit) * a) as u8, 1.0),
    );
    let label_col = if hero {
        [248, 252, 255]
    } else if quit {
        mix_rgb([235, 200, 210], [255, 255, 255], lit * 0.3)
    } else {
        mix_rgb(TEXT, [255, 255, 255], lit * 0.5)
    };
    let label_x = rect.x + (if hero { 50.0 } else { 40.0 }) * s;
    text.draw_hdr(
        btn.label.as_str(),
        FontId::Bold,
        font_px,
        label_x,
        rect.y + rect.h * 0.5,
        AlignX::Left,
        AlignY::Center,
        label_col,
        a,
        true,
    );
}

/// Display name for a mutator id. Unknown ids are humanised rather than shown raw.
fn mutator_display_name(id: &str) -> String {
    match mutator_by_id(id) {
        Some(def) => def.name.to_string(),
        None => id
            .split('_')
            .filter(|word| !word.is_empty())
            .map(|word| {
                let mut chars = word.chars();
                chars
                    .next()
                    .map(|first| first.to_uppercase().chain(chars).collect::<String>())
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(" "),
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
    /// Left edge of the action column on desktop.
    left: f32,
    title_y: f32,
    btn_rects: Vec<UiRect>,
    mut_rects: Vec<UiRect>,
    /// Top edge of the mutator chip grid.
    mut_y: f32,
    spotlight_rect: Option<UiRect>,
    ship_rect: Option<UiRect>,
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
                self.settings.arena_margin = snap_arena(self.settings.arena_margin + step * 0.05);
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
                self.settings.arena_margin =
                    snap_arena(ARENA_MARGIN_MIN + t * (ARENA_MARGIN_MAX - ARENA_MARGIN_MIN));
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
                draw_sec(ui_text, 3, &format!("Arena Size: {arena_pct}%"));
                let arena_frac = ((self.settings.arena_margin - ARENA_MARGIN_MIN)
                    / (ARENA_MARGIN_MAX - ARENA_MARGIN_MIN))
                    .clamp(0.0, 1.0);
                draw_arena_mark(ui_alpha, ui_text, p.arena_slider, s);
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
            &format!("Arena Size: {arena_pct}%"),
            "",
        );
        draw_arena_mark(ui_alpha, ui_text, l.arena_slider, s);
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
/// Arena sizes move in 5% steps.
fn snap_arena(value: f32) -> f32 {
    ((value * 20.0).round() / 20.0).clamp(ARENA_MARGIN_MIN, ARENA_MARGIN_MAX)
}

/// A tick on the arena slider at 100%, the standard size.
fn draw_arena_mark(sdf: &mut SdfBatch, text: &mut TextBatch, track: UiRect, scale: f32) {
    let x = track.x
        + track.w * (1.0 - ARENA_MARGIN_MIN) / (ARENA_MARGIN_MAX - ARENA_MARGIN_MIN);
    sdf.line(
        x,
        track.y - 5.0 * scale,
        x,
        track.y + track.h + 5.0 * scale,
        2.0 * scale,
        linear_rgba(GOLD, 235, 1.0),
    );
    text.draw(
        "100%",
        FontId::Bold,
        pt_px(8.0, scale, 7.0),
        x,
        track.y - 13.0 * scale,
        AlignX::Center,
        AlignY::Center,
        GOLD,
        235,
        false,
    );
}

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

/// Guide text for pickups whose rules differ from the art catalog: name, effect, tip, note.
fn newer_powerup_text(key: &str) -> Option<(&'static str, String, &'static str, &'static str)> {
    let surge = |table: &[f32; 4]| {
        format!(
            "+{:.0}% / {:.0}% / {:.0}% at tier I / II / III.",
            table[1] * 100.0,
            table[2] * 100.0,
            table[3] * 100.0
        )
    };
    let more = "Grab again for the next tier.";
    Some(match key {
        "damage" => ("Damage Surge (DMG)", format!("Damage {}", surge(&SURGE_DAMAGE)), more, "Red pickup. Up to 24 s."),
        "firerate" => ("Fire Surge", format!("Fire rate {}", surge(&SURGE_FIRE)), more, "Yellow pickup. Up to 24 s."),
        "speed" => ("Speed Surge", format!("Speed {}", surge(&SURGE_SPEED)), more, "Blue pickup. Up to 24 s."),
        "nova" => ("Nova Bomb", "Clears enemy shots and blasts nearby enemies.".to_string(), "Grab it when surrounded.", "Rare pickup."),
        "aegis" => ("Phase Ward", format!("Nothing can hurt you for {AEGIS_SECONDS} s."), "Fly through danger.", "Rare pickup."),
        "datacore" => ("Data Core", format!("Gives {:.0}% of a level.", DATACORE_LEVEL_FRAC * 100.0), "Grab it any time.", "Rare pickup."),
        "apex" => ("Apex Core", "All three surges at tier III.".to_string(), "Attack while it lasts.", "Rare pickup."),
        _ => return None,
    })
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
        "chaser" => "When it flickers out, turn to where it reappears and step aside.",
        "ranged" => "Dodge the disc going out, then watch for it coming back.",
        "sniper" => "Cross the beam as it locks, and expect a quick second shot.",
        "bomber" => "Leave the rings sideways, not along your own path.",
        "tank" => "Dash through its shockwave. Its hull explodes on destruction.",
        "charger" => "Cross its lane early and keep off the burning road.",
        "swarm" => "Keep a gap open and thin the pack as it regroups.",
        "egg_sac" => "Destroy the nest early and stay clear of the acid it leaves.",
        "spitter" => "Turn away before the acid arms where you were heading.",
        "flyer" => "Step away from its pass line and slip between the darts.",
        "engineer" => "Get out from between its mines before the fence fires.",
        "boss_thunder" => "Dodge across the gaps between electric lines.",
        "boss_laser" => "Break the crystals to cut down the reflected beams.",
        "boss_trapmaster" => "Leave the molten pools and keep an escape lane.",
        "boss_swarmqueen" => "Clear the hatchlings before the next dive.",
        "boss_brute" => "Dash through each shockwave ring; bait its rush into a wall.",
        "boss_abyss_gaze" => "Dash through the cage wall to break out. Shots pass through it.",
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
            e("chaser", "Chaser", "C", "Phase Stalker. Flickers out, reappears beside or behind you, winds up, then slashes. Every third attack is a plain frontal lunge.", "Watch for the collapsing cross, find it at your flank, and step across its new lunge line.", "Never where you left it."),
            e("ranged", "Ranged", "R", "Discus thrower. Marks a lane, throws one large disc that stops past you, then flies back. It cannot throw again until the disc is due.", "Step off the lane, then stay clear of the return path. Press it while it is empty-handed.", "What it throws, it wants back."),
            e("sniper", "Sniper", "SN", "Keeps long range, locks and fires a high-damage beam. From wave 4 a miss makes it sidestep and fire one quicker second shot.", "Cross the beam after the lock settles, then be ready to do it once more.", "A patient scope that hates to miss."),
            e("bomber", "Bomber", "B", "Carpet Runner. Alternates a single slow-fuse bomb on your escape pocket with a row of bombs that walks along your path.", "Break sideways out of the marked rings instead of running down the row.", "Loads unstable cores and lays them like paving."),
            e("tank", "Tank", "T", "Quake Guard. Up close it stomps out a ground shockwave; at range it marks a long cannon lane (or a 2-round burst during surges). Bursts on death.", "Dash through the ring as it reaches you, or outrun it. From afar, cross the marked cannon lane.", "Built to make the floor itself hit you."),
            e("charger", "Charger", "CH", "Comet Ram. Locks a lane and charges through you, leaving a burning road. A charge into the wall leaves it dazed.", "Sidestep early, do not step back into the fire, and punish it while it is dazed at the wall.", "A comet with nowhere to be but through you."),
            e("swarm", "Swarmer", "SW", "Three spawn-keyed packs cycle through encircle, a short surge tell, a committed dive, and regroup.", "Keep an exit route through the ring; use each regroup lull to thin the pack.", "One fighter is harmless; coordinated entry closes routes."),
            e("egg_sac", "Egg Sac", "EG", "Stationary nest hatches up to three Swarmers after its 4s timer, if the arena spawn cap allows, and leaves an acid pool behind.", "Destroy the sac before the timer expires, or clear the spot before the acid arms.", "An unattended nest converts time into pressure."),
            e("spitter", "Spitter", "SP", "Acid Mortar. Lobs acid pools across the ground you are heading to, and spits one aimed shot between lobs.", "The warning circles show where not to go. Change direction before they arm.", "It does not aim at you. It aims at where you will be."),
            e("flyer", "Flyer", "FL", "Strafing Run. Marks a line that passes beside you, flies it at speed and drops a string of slow darts toward your side.", "Move away from the line, or dash through a gap between the darts.", "Never rams what it can rake."),
            e("engineer", "Engineer", "EN", "Fence Builder. Plants delayed mines, links nearby pairs with an electric fence, shields allies, and fires an arc-bolt when mines are capped.", "Leave the line between its mines during the cyan warning, then focus the Engineer.", "Turns two mines into a wall."),
            e("boss_thunder", "Boss: Storm Sovereign", "SS", "Chains rapid multi-blinks leaving energized electric tripwires, locks converging thunder cross-cages, and channels a Phase III spiral storm surge.", "Move during each vanish, step clear of the blink tripwires, and cross between the marked cage rails.", "A storm that turns every pause into a target."),
            e("boss_laser", "Boss: Prisma Overlord", "PO", "Sweeps opposed front-and-rear laser scissors (up to a 4-beam windmill), deploys destructible refraction crystals that split feeder beams into tri-lanes, and fires led prism fans.", "Rotate with the opposed sweep and shatter refraction crystals before they refract across the arena.", "Its charge shows the full danger arc before the sweep begins."),
            e("boss_trapmaster", "Boss: Forge Warden", "FW", "Sculpts horseshoe spike funnels and barricades synced with forge fans, lobs molten slag bombs that leave burning pools, and telegraphs Engineer call-ins.", "Exit the horseshoe mouth early, keep clear of molten pools, and interrupt its Engineer escort.", "It attacks the space you plan to occupy."),
            e("boss_swarmqueen", "Boss: Brood Matriarch", "BM", "Launches parabolic artillery eggs to opposite flanks, rallies live Swarmers into synchronized dives alongside led acid fans, and sweeps across the arena dropping spore pods.", "Intercept flank eggs before they hatch, strafe across her acid fan, and avoid her spore-pod wake.", "Every ignored egg becomes another problem."),
            e("boss_brute", "Boss: Gorgon Juggernaut", "GJ", "Pounds the ground in combos that send out shockwave rings, leaps onto a marked spot, splits the floor with molten fault lines, bull-rushes and heaves boulders.", "Dash through each ring as it reaches you, leave the landing marker, and bait a rush into the wall for a long stun.", "Its weapon is the floor you stand on."),
            e("boss_abyss_gaze", "Boss: Ocular Abyss", "OA", "Casts a glowing violet containment cage that restricts ship movement (while letting all your shots pass freely), rains choreographed Void Meteors inside, and sweeps twin iris scissor beams.", "Leave the marked circle before it closes. If you are caught, dash through the wall to break out, or shatter it with a charged Ultra.", "A predatory rift that shrinks your floor without blocking your guns."),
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
        let catalog = crate::render::powerup_art::POWERUP_CATALOG;
        let timing = |key: &str, deal: &str| {
            crate::sim::powerup::powerup_timing_description(key)
                .map(|timing| format!("{deal} {timing}"))
                .unwrap_or_else(|| deal.to_string())
        };
        let mut out: Vec<GuideEntry> = catalog
            .iter()
            .map(|m| {
                let mut entry = GuideEntry {
                    key: m.key,
                    name: format!("{} ({})", m.name, m.short_code),
                    icon: m.short_code,
                    what: format!(
                        "[{}] {}",
                        crate::render::powerup_art::tier_label(m.tier),
                        m.what
                    ),
                    deal: timing(m.key, m.deal),
                    lore: m.lore.to_string(),
                    accent: powerup_color(m.key),
                };
                if let Some((name, what, deal, note)) = newer_powerup_text(m.key) {
                    entry.name = name.to_string();
                    entry.what = what;
                    // The Ward's text already states its exact time.
                    entry.deal = if m.key == "aegis" {
                        deal.to_string()
                    } else {
                        timing(m.key, deal)
                    };
                    entry.lore = note.to_string();
                }
                entry
            })
            .collect();
        for key in ["nova", "aegis", "datacore", "apex"] {
            if catalog.iter().any(|m| m.key == key) {
                continue;
            }
            if let Some((name, what, deal, note)) = newer_powerup_text(key) {
                out.push(GuideEntry {
                    key,
                    name: name.to_string(),
                    icon: "PW",
                    what,
                    deal: if key == "aegis" {
                        deal.to_string()
                    } else {
                        timing(key, deal)
                    },
                    lore: note.to_string(),
                    accent: powerup_color(key),
                });
            }
        }
        out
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
                deal: "Save 3-4 Ultra charges to shatter boss cages, wipe projectiles/hazards, and take over half of a boss's health. Bosses, elites and objectives charge Ultra; ordinary kills barely do.".to_string(),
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
            GuideEntry {
                key: "perfect_dodge",
                name: "Perfect Dodge & Focus".to_string(),
                icon: "PD",
                what: "A dash that clips a lethal hit's edge is a Perfect Dodge: +150 score, +6 Ultra charge and Focus.".to_string(),
                deal: "Focus slows enemies to about 30% speed for 0.85 s.".to_string(),
                lore: "Perfect Dodges are counted in the run report and feed the letter grade.".to_string(),
                accent: [235, 245, 160],
            },
            GuideEntry {
                key: "squads",
                name: "Enemy Squads".to_string(),
                icon: "SQ",
                what: "Enemies hold different sides of you and take turns to press. One squad cuts off the way you are heading.".to_string(),
                deal: "There is always a gap: change direction and break out through it.".to_string(),
                lore: "Standing still for 3 seconds tightens the ring.".to_string(),
                accent: [255, 170, 130],
            },
            GuideEntry {
                key: "break_gauge",
                name: "Boss Break Gauge".to_string(),
                icon: "BG",
                what: "Sustained damage fills a boss's break gauge. A full gauge breaks it: its attack is cancelled.".to_string(),
                deal: "A broken boss is helpless for 2.6 s and takes 35% more damage.".to_string(),
                lore: "The gauge drains after 2.5 s without damage, so keep hitting.".to_string(),
                accent: [255, 150, 105],
            },
            GuideEntry {
                key: "boss_armor",
                name: "Boss Armour".to_string(),
                icon: "BA",
                what: format!(
                    "One hit takes at most {:.0}% of a boss. Fast bursts are softened.",
                    BOSS_HIT_CAP * 100.0
                ),
                deal: "ARMOURED on the boss bar: keep firing.".to_string(),
                lore: "It wears off within seconds when the pressure drops.".to_string(),
                accent: [190, 210, 235],
            },
        ]
    }

    fn systems_entries() -> Vec<GuideEntry> {
        let entry = |key: &'static str,
                     name: &str,
                     icon: &'static str,
                     what: String,
                     deal: &str,
                     lore: &str,
                     accent: [u8; 3]| GuideEntry {
            key,
            name: name.to_string(),
            icon,
            what,
            deal: deal.to_string(),
            lore: lore.to_string(),
            accent,
        };
        let mut out = vec![
            entry(
                "levels",
                "Levels & Milestones",
                "LV",
                format!(
                    "Each level: +{:.0}% damage, +{} hull, 1 of 3 cards.",
                    LEVEL_DAMAGE * 100.0,
                    LEVEL_HULL
                ),
                "Every 5th level: Rare or better.",
                "The pause screen shows where your damage comes from.",
                SUCCESS,
            ),
            entry(
                "rarity",
                "Card Rarity",
                "RA",
                "Common +1 level, Rare +2, Epic +3.".to_string(),
                "Read the NOW > NEXT line.",
                "Epic cards grow more common as you level.",
                Rarity::Epic.color(),
            ),
            entry(
                "cores",
                "Cores",
                "CO",
                format!("Plain stat upgrades with {CORE_MAX_RANK} levels."),
                "One is in almost every draft.",
                "Power, Cadence, Precision, Hull, Thruster and Barrier.",
                [255, 214, 140],
            ),
            entry(
                "surges",
                "Surges & Stacking Time",
                "SU",
                format!(
                    "Damage, fire and speed pickups: {SURGE_SECONDS:.0} s, tiers I to III."
                ),
                "Grab again for a higher tier and more time.",
                "Other timed pickups stack up to double their time.",
                GOLD,
            ),
            entry(
                "weapon_marks",
                "Weapon Marks",
                "MK",
                format!(
                    "Collect a weapon again for MK II to V, +{:.0}% damage each.",
                    MASTERY_DAMAGE * 100.0
                ),
                "Marks last for the run.",
                "The mark shows next to the weapon name.",
                [255, 168, 118],
            ),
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
            GuideEntry {
                key: "stardust",
                name: "Stardust & Permanent Upgrades".to_string(),
                icon: "SD",
                what: "Stardust is paid when a run ends: 4 per wave past the first, 1 per 8 kills, 20 per boss.".to_string(),
                deal: "Spend it in the Hangar's Upgrades tab.".to_string(),
                lore: "Upgrades carry into every run; Daily Challenge ignores them.".to_string(),
                accent: GOLD,
            },
            GuideEntry {
                key: "rerolls",
                name: "Draft Rerolls".to_string(),
                icon: "RR",
                what: "A level-up draft can be rerolled. Each run starts with one reroll.".to_string(),
                deal: "Mutation Splicer adds one reroll per level, up to 3 more.".to_string(),
                lore: "Rerolls reset each run.".to_string(),
                accent: [255, 140, 205],
            },
            GuideEntry {
                key: "evo_storm",
                name: "Evolution: Storm Lattice".to_string(),
                icon: "EX",
                what: "Recipe: a maxed Arc Conduit plus any level of Pulse Nova.".to_string(),
                deal: "Both mutations must be owned to forge it.".to_string(),
                lore: "Recipes are fixed.".to_string(),
                accent: [194, 132, 255],
            },
            GuideEntry {
                key: "evo_bullet",
                name: "Evolution: Bullet Tempest".to_string(),
                icon: "EX",
                what: "Recipe: a maxed Twin Barrels plus any level of Hair Trigger.".to_string(),
                deal: "Both mutations must be owned to forge it.".to_string(),
                lore: "Recipes are fixed.".to_string(),
                accent: [194, 132, 255],
            },
            GuideEntry {
                key: "evo_solar",
                name: "Evolution: Solar Halo".to_string(),
                icon: "EX",
                what: "Recipe: a maxed Orbital Blades plus any level of Detonator.".to_string(),
                deal: "Both mutations must be owned to forge it.".to_string(),
                lore: "Recipes are fixed.".to_string(),
                accent: [194, 132, 255],
            },
            GuideEntry {
                key: "evo_singularity",
                name: "Evolution: Singularity Lance".to_string(),
                icon: "EX",
                what: "Recipe: a maxed Rail Core plus any level of Prism Split.".to_string(),
                deal: "Both mutations must be owned to forge it.".to_string(),
                lore: "Recipes are fixed.".to_string(),
                accent: [194, 132, 255],
            },
            GuideEntry {
                key: "evo_swarm",
                name: "Evolution: Swarm Carrier".to_string(),
                icon: "EX",
                what: "Recipe: a maxed Wingman Pod plus any level of Core Dynamo.".to_string(),
                deal: "Both mutations must be owned to forge it.".to_string(),
                lore: "Recipes are fixed.".to_string(),
                accent: [194, 132, 255],
            },
            GuideEntry {
                key: "evo_phantom",
                name: "Evolution: Phantom Drive".to_string(),
                icon: "EX",
                what: "Recipe: a maxed Phase Missiles plus any level of Tractor Core.".to_string(),
                deal: "Both mutations must be owned to forge it.".to_string(),
                lore: "Recipes are fixed.".to_string(),
                accent: [194, 132, 255],
            },
            GuideEntry {
                key: "evo_zero",
                name: "Evolution: Absolute Zero".to_string(),
                icon: "EX",
                what: "Recipe: a maxed Cryo Rounds plus any level of Aegis Weave.".to_string(),
                deal: "Freezes nearby enemies.".to_string(),
                lore: "Recipes are fixed.".to_string(),
                accent: [194, 132, 255],
            },
            GuideEntry {
                key: "evo_reaper",
                name: "Evolution: Reaper Protocol".to_string(),
                icon: "EX",
                what: "Recipe: a maxed Executioner plus any level of Slipstream.".to_string(),
                deal: "Kills stack damage.".to_string(),
                lore: "Recipes are fixed.".to_string(),
                accent: [194, 132, 255],
            },
            GuideEntry {
                key: "signatures",
                name: "Boss Signature Attacks".to_string(),
                icon: "SA",
                what: "Each boss has a named signature attack. Breaking the boss cancels the attack it is performing.".to_string(),
                deal: "Watch its telegraph and keep the break gauge in mind.".to_string(),
                lore: "Signatures define each boss's fight.".to_string(),
                accent: [255, 110, 125],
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

        // Tabs sit below the title and subtitle, which are anchored to the panel top.
        let top_y = panel_y + panel_h - 128.0 * s;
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

        // Fit as many rows as the space allows, then share that space evenly between them.
        let row_top = top_y - 22.0 * s;
        let row_gap = 8.0 * s;
        let nav_top = panel_y + 72.0 * s;
        let span = (row_top - nav_top).max(0.0);
        let rows_per_page =
            (((span + row_gap) / (64.0 * s + row_gap)).floor() as usize).clamp(1, 5);
        let row_h = ((span - row_gap * (rows_per_page - 1) as f32) / rows_per_page as f32)
            .clamp(64.0 * s, 86.0 * s);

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
            l.panel.y + l.panel.h - 30.0 * s,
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
            l.panel.y + l.panel.h - 62.0 * s,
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

/// One owned mutation, evolution or core on the status panel.
struct BuildRow {
    name: &'static str,
    level: String,
    effect: String,
    accent: [u8; 3],
}

/// Snapshot of the ship taken when the game pauses.
struct ShipStatus {
    sheet: StatSheet,
    xp: i32,
    xp_next: i32,
    hull: i32,
    shield: i32,
    build: Vec<BuildRow>,
}

impl ShipStatus {
    fn from_sim(sim: &SimState) -> Self {
        let owned = &sim.mutations;
        let mut build = Vec::new();
        for evo in EVOLUTIONS.iter().filter(|e| owned.stacks_of(e.def.key) > 0) {
            build.push(BuildRow {
                name: evo.def.title,
                level: "EVO".to_string(),
                effect: evolution_effect(evo.def.key, evo.def.desc).to_string(),
                accent: GOLD,
            });
        }
        for def in MUTATIONS.iter().chain(CORES) {
            let level = owned.stacks_of(def.key);
            if level > 0 {
                build.push(BuildRow {
                    name: def.title,
                    level: format!("{level}/{}", max_stacks(def.key)),
                    effect: level_effect(def.key, level),
                    accent: def.accent,
                });
            }
        }
        Self {
            sheet: sim.stat_sheet(),
            xp: sim.xp,
            xp_next: sim.xp_next.max(1),
            hull: sim.player.hp.max(0),
            shield: sim.player.shield.max(0),
            build,
        }
    }

    fn stat_rows(&self) -> [(&'static str, String); 9] {
        let s = &self.sheet;
        let weapon = if s.weapon_mark > 1 {
            format!("{} MK {}", s.weapon, roman(s.weapon_mark))
        } else {
            s.weapon.clone()
        };
        [
            ("Weapon", weapon),
            (
                "Damage per hit",
                format!("{:.0} x {}", s.hit_damage, s.projectiles),
            ),
            ("Shots per second", format!("{:.1}", s.shots_per_second)),
            (
                "Critical hits",
                format!("{:.0}%  for x{:.2}", s.crit_chance * 100.0, s.crit_mult),
            ),
            ("Average DPS", format!("{:.0}", s.gun_dps)),
            ("Hull", format!("{} / {}", self.hull, s.max_hull)),
            ("Shield", format!("{}", self.shield)),
            ("Speed", format!("{:.0}", s.speed)),
            ("Dash recharge", format!("{:.2} s", s.dash_seconds)),
        ]
    }
}

/// Evolutions have one level, so the panel states their effect in a few words.
fn evolution_effect(key: &str, desc: &'static str) -> &'static str {
    match key {
        "evo_storm_lattice" => "Hits 5 foes every 2.2 s",
        "evo_bullet_tempest" => "14-way ring every 12 shots",
        "evo_solar_halo" => "Solar pulse every 1.5 s",
        "evo_singularity_lance" => "Huge bolt every 7 shots",
        "evo_swarm_carrier" => "5 missiles every 3 s",
        "evo_phantom_drive" => "Dash echoes explode",
        "evo_absolute_zero" => "Freezes foes every 5 s",
        "evo_reaper_protocol" => "+3% per kill, up to +45%",
        _ => desc,
    }
}

fn roman(n: u8) -> &'static str {
    ["", "I", "II", "III", "IV", "V"][n.min(5) as usize]
}

struct PauseLayout {
    s: f32,
    compact: bool,
    /// Panel with the title and the buttons.
    menu: UiRect,
    status: Option<UiRect>,
    resume: UiRect,
    quit: UiRect,
    page: Option<UiRect>,
}

pub struct PauseScreen {
    btn_resume: ButtonStyle,
    btn_quit: ButtonStyle,
    btn_page: ButtonStyle,
    status: Option<ShipStatus>,
    /// On small screens the status panel has two pages.
    build_page: bool,
    compact: bool,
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
            btn_page: ButtonStyle::new("Show Build", PANEL, ACCENT),
            status: None,
            build_page: false,
            compact: false,
            focus: 0,
            hovered_pos: [0.0, 0.0],
            has_pointer: false,
        }
    }

    pub fn open(&mut self) {
        self.focus = 0;
        self.build_page = false;
    }

    /// Takes the numbers shown on the SHIP STATUS panel. `None` hides the panel.
    pub fn set_sim(&mut self, sim: Option<&SimState>) {
        self.status = sim.map(ShipStatus::from_sim);
    }

    fn toggle_page(&mut self) {
        self.build_page = !self.build_page;
        self.btn_page.label = if self.build_page {
            "Show Stats"
        } else {
            "Show Build"
        }
        .to_string();
    }

    pub fn update(&mut self, dt: f32, view_w: u32, view_h: u32, reduce_motion: bool) {
        if !self.build_page {
            self.btn_page.label = "Show Build".to_string();
        }
        let l = self.layout(view_w, view_h);
        self.compact = l.page.is_some();
        if !self.compact && self.focus > 1 {
            self.focus = 0;
        }
        let [mx, my] = self.hovered_pos;
        let over = |r: UiRect| self.has_pointer && r.contains(mx, my);
        let (on_res, on_quit, on_page) = (over(l.resume), over(l.quit), l.page.is_some_and(over));
        self.btn_resume.focused = self.focus == 0;
        self.btn_quit.focused = self.focus == 1;
        self.btn_page.focused = self.focus == 2;
        self.btn_resume.update_hover(on_res, dt, reduce_motion);
        self.btn_quit.update_hover(on_quit, dt, reduce_motion);
        self.btn_page.update_hover(on_page, dt, reduce_motion);
    }

    pub fn on_mouse_move(&mut self, x: f32, y: f32) {
        self.hovered_pos = [x, y];
        self.has_pointer = true;
    }

    pub fn on_mouse_press(&mut self, x: f32, y: f32, view_w: u32, view_h: u32) -> PauseAction {
        let l = self.layout(view_w, view_h);
        if l.resume.contains(x, y) {
            return PauseAction::Resume;
        }
        if l.quit.contains(x, y) {
            return PauseAction::QuitToMenu;
        }
        if l.page.is_some_and(|r| r.contains(x, y)) {
            self.toggle_page();
        }
        PauseAction::None
    }

    pub fn on_key(&mut self, move_vert: isize, activate: bool, esc: bool) -> PauseAction {
        if esc {
            return PauseAction::Resume;
        }
        if move_vert != 0 {
            let count = if self.compact { 3 } else { 2 };
            self.focus = (self.focus as isize + move_vert).rem_euclid(count) as usize;
        }
        if activate {
            match self.focus {
                0 => return PauseAction::Resume,
                1 => return PauseAction::QuitToMenu,
                _ => self.toggle_page(),
            }
        }
        PauseAction::None
    }

    fn layout(&self, view_w: u32, view_h: u32) -> PauseLayout {
        let safe = ui_safe_rect(view_w, view_h);
        let (cx, cy) = safe.center();
        let d = ui_density();
        if self.status.is_none() {
            let s = ui_scale(view_w, view_h).min(safe.h / 280.0);
            let bw = (226.0 * s).min(safe.w * 0.72);
            let bh = 46.0 * s;
            let resume = UiRect::new(cx - bw * 0.5, cy + 6.0 * s, bw, bh);
            let quit = UiRect::new(cx - bw * 0.5, cy - 48.0 * s, bw, bh);
            let pw = (410.0 * s).min(safe.w - 20.0 * s);
            let bottom = quit.y - 74.0 * s;
            let menu = UiRect::new(cx - pw * 0.5, bottom, pw, resume.y + bh + 76.0 * s - bottom);
            return PauseLayout {
                s,
                compact: false,
                menu,
                status: None,
                resume,
                quit,
                page: None,
            };
        }
        let wide = safe.w > safe.h * 1.15;
        let compact = !wide || safe.h / d < 560.0;
        // Design sizes: menu column, status panel and the space between them.
        let (mw, sw, sh, gap) = match (wide, compact) {
            (true, false) => (260.0, 700.0, 540.0, 14.0),
            (true, true) => (180.0, 520.0, 320.0, 10.0),
            _ => (520.0, 520.0, 320.0, 10.0),
        };
        let (tw, th) = if wide {
            (mw + gap + sw, sh)
        } else {
            (sw, sh + gap + 190.0)
        };
        let s = (safe.w / (tw + 16.0))
            .min(safe.h / (th + if compact { 12.0 } else { 40.0 }))
            .min(if compact { 2.0 * d } else { 1.6 * d });
        let left = cx - tw * s * 0.5;
        let bottom = cy - th * s * 0.5;
        let (menu, status) = if wide {
            (
                UiRect::new(left, bottom, mw * s, sh * s),
                UiRect::new(left + (mw + gap) * s, bottom, sw * s, sh * s),
            )
        } else {
            (
                UiRect::new(left, bottom, mw * s, 190.0 * s),
                UiRect::new(left, bottom + (190.0 + gap) * s, sw * s, sh * s),
            )
        };
        let bw = (menu.w - 28.0 * s).min(232.0 * s);
        let bh = 42.0 * s;
        let bx = menu.x + (menu.w - bw) * 0.5;
        let first = menu.y + menu.h - (if compact { 66.0 } else { 150.0 }) * s - bh;
        let step = bh + 10.0 * s;
        let resume = UiRect::new(bx, first, bw, bh);
        let quit = UiRect::new(bx, first - step, bw, bh);
        let page = compact.then(|| {
            let y = if wide { menu.y + 16.0 * s } else { first - 2.0 * step };
            UiRect::new(bx, y, bw, bh)
        });
        PauseLayout {
            s,
            compact,
            menu,
            status: Some(status),
            resume,
            quit,
            page,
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
        reduce_motion: bool,
    ) {
        let l = self.layout(view_w, view_h);
        let s = l.s;
        let w = view_w as f32;
        let h = view_h as f32;
        let dim = if l.status.is_some() { 215 } else { 170 };
        ui_alpha.panel(0.0, 0.0, w, h, 0.0, linear_rgba([4, 8, 16], dim, 1.0));

        // Panel framing the title, the choices and the key hints.
        let p = l.menu;
        let cx = p.x + p.w * 0.5;
        draw_panel(ui_alpha, p, 14.0 * s, 1.6 * s, [10, 20, 34], 215, ACCENT, 110, 8.0 * s);
        ui_add.line(
            p.x + 18.0 * s,
            p.y + p.h - 1.0,
            p.x + p.w - 18.0 * s,
            p.y + p.h - 1.0,
            1.6,
            linear_rgba(ACCENT, 120, 1.3),
        );

        // Title row: icon, PAUSED, and a thin rule underneath.
        let title_y = p.y + p.h - if l.compact { 30.0 } else { 40.0 } * s;
        draw_icon(
            IconId::HudPause,
            cx - 70.0 * s,
            title_y,
            10.0 * s,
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
            pt_px(if l.status.is_some() && l.compact { 19.0 } else { 26.0 }, s, 14.0),
            cx + 10.0 * s,
            title_y,
            AlignX::Center,
            AlignY::Center,
            TEXT,
            1.05,
            true,
        );
        let rule = (p.w * 0.5 - 16.0 * s).min(120.0 * s);
        ui_add.line(
            cx - rule,
            title_y - 24.0 * s,
            cx + rule,
            title_y - 24.0 * s,
            1.0,
            linear_rgba(ACCENT, 90, 1.0),
        );

        let bpx = pt_px(15.5, s, 11.0);
        let mut buttons = vec![
            (l.resume, &self.btn_resume, Some((IconId::NavResume, [100, 220, 255]))),
            (l.quit, &self.btn_quit, Some((IconId::NavQuit, [200, 70, 90]))),
        ];
        if let Some(r) = l.page {
            buttons.push((r, &self.btn_page, None));
        }
        for (rect, style, icon) in buttons {
            draw_button(ui_alpha, ui_text, rect, style, bpx, s);
            if let Some((icon, color)) = icon {
                draw_icon(
                    icon,
                    rect.x + 22.0 * s,
                    rect.y + rect.h * 0.5,
                    8.5 * s,
                    color,
                    1.0,
                    0.0,
                    reduce_motion,
                    ui_alpha,
                    ui_add,
                );
            }
        }

        if let (Some(rect), Some(status)) = (l.status, self.status.as_ref()) {
            self.draw_status(status, rect, s, l.compact, ui_alpha, ui_text, fonts);
        }

        // Key hints as keycaps with their action. Small screens are touch screens: no hints.
        if l.compact {
            return;
        }
        let hint_px = pt_px(10.5, s, 9.0);
        let hints = [("ESC", "Back"), ("UP DOWN", "Move"), ("ENTER", "Select")];
        let cap_h = 18.0 * s;
        let items: Vec<(f32, f32, &str, &str)> = hints
            .iter()
            .map(|(key, label)| {
                let key_w = estimate_text_w(key, hint_px, true) + 12.0 * s;
                let label_w = estimate_text_w(label, hint_px, false);
                (key_w, label_w, *key, *label)
            })
            .collect();
        let gap = 16.0 * s;
        let total: f32 = items.iter().map(|(kw, lw, _, _)| kw + 6.0 * s + lw).sum::<f32>()
            + gap * (items.len() as f32 - 1.0);
        // One centred row, or a column when the menu panel is narrow.
        let column = total > p.w - 16.0 * s;
        let mut x = cx - total * 0.5;
        for (index, (key_w, label_w, key, label)) in items.into_iter().enumerate() {
            let row_y = if column {
                p.y + (78.0 - 26.0 * index as f32) * s
            } else {
                p.y + 30.0 * s
            };
            if column {
                x = cx - 62.0 * s;
            }
            ui_alpha.panel(x, row_y - cap_h * 0.5, key_w, cap_h, 4.0 * s, linear_rgba([36, 58, 86], 235, 1.0));
            ui_alpha.panel_outline(
                x,
                row_y - cap_h * 0.5,
                key_w,
                cap_h,
                4.0 * s,
                1.0,
                linear_rgba(ACCENT, 150, 1.0),
            );
            ui_text.draw(key, FontId::Bold, hint_px, x + key_w * 0.5, row_y, AlignX::Center, AlignY::Center, TEXT, 245, false);
            ui_text.draw(
                label,
                FontId::Regular,
                hint_px,
                x + key_w + 6.0 * s,
                row_y,
                AlignX::Left,
                AlignY::Center,
                MUTED,
                235,
                false,
            );
            x += key_w + 6.0 * s + label_w + gap;
        }
    }

    fn draw_status(
        &self,
        status: &ShipStatus,
        r: UiRect,
        s: f32,
        compact: bool,
        ui_alpha: &mut SdfBatch,
        ui_text: &mut TextBatch,
        fonts: &FontPack,
    ) {
        draw_panel(ui_alpha, r, 14.0 * s, 1.6 * s, [10, 20, 34], 235, ACCENT, 110, 8.0 * s);
        let top = r.y + r.h;
        // x and y are design units from the panel's top left corner.
        let put = |text: &mut TextBatch,
                   value: &str,
                   font: FontId,
                   px: f32,
                   x: f32,
                   y: f32,
                   align: AlignX,
                   color: [u8; 3],
                   max_w: f32| {
            // Shrink a little before cutting words off.
            let want = fonts.measure(font, px * s, value).0;
            let px = px * (max_w * s / want.max(1.0)).clamp(0.85, 1.0);
            text.draw(
                fonts.fit_text(font, px * s, value, max_w * s),
                font,
                px * s,
                r.x + x * s,
                top - y * s,
                align,
                AlignY::Center,
                color,
                250,
                false,
            );
        };
        let width = r.w / s;
        let sheet = &status.sheet;
        put(ui_text, "SHIP STATUS", FontId::Head, 19.0, 18.0, 22.0, AlignX::Left, TEXT, 200.0);
        let mint = [110, 242, 212];
        put(
            ui_text,
            &format!(
                "LEVEL {}   ·   XP {} / {}",
                sheet.level, status.xp, status.xp_next
            ),
            FontId::Bold,
            13.5,
            width - 18.0,
            22.0,
            AlignX::Right,
            mint,
            300.0,
        );
        let frac = (status.xp as f32 / status.xp_next as f32).clamp(0.0, 1.0);
        let bar_w = r.w - 36.0 * s;
        ui_alpha.panel(r.x + 18.0 * s, top - 42.0 * s, bar_w, 6.0 * s, 3.0 * s, linear_rgba([28, 40, 62], 255, 1.0));
        if frac > 0.0 {
            ui_alpha.panel(
                r.x + 18.0 * s,
                top - 42.0 * s,
                (bar_w * frac).max(6.0 * s),
                6.0 * s,
                3.0 * s,
                linear_rgba(mint, 240, 1.0),
            );
        }

        if compact && self.build_page {
            put(ui_text, "BUILD", FontId::Bold, 13.0, 18.0, 58.0, AlignX::Left, GOLD, 200.0);
            let rows = status.build.len().div_ceil(2).max(1);
            let row_h = (232.0 / rows as f32).min(22.0);
            let col_w = (width - 36.0 - 12.0) * 0.5;
            for (i, row) in status.build.iter().enumerate() {
                let x = 18.0 + (i / rows) as f32 * (col_w + 12.0);
                let y = 80.0 + (i % rows) as f32 * row_h;
                Self::build_row(&put, ui_text, row, x, y, row_h, col_w);
            }
        } else {
            let (lx, lw, mut y, step) = if compact {
                (18.0, 232.0, 60.0, 24.0)
            } else {
                (18.0, 272.0, 96.0, 22.0)
            };
            if !compact {
                put(ui_text, "SHIP", FontId::Bold, 13.0, lx, 68.0, AlignX::Left, GOLD, lw);
            }
            for (label, value) in status.stat_rows() {
                put(ui_text, label, FontId::Regular, 13.0, lx, y, AlignX::Left, MUTED, 120.0);
                put(ui_text, &value, FontId::Bold, 13.5, lx + lw, y, AlignX::Right, TEXT, lw - 118.0);
                y += step;
            }
            // Damage multipliers: beside the stats on small screens, under them otherwise.
            let (x, w, mut y) = if compact {
                (274.0, width - 274.0 - 18.0, 60.0)
            } else {
                (lx, lw, y + 14.0)
            };
            put(ui_text, "WHERE YOUR DAMAGE COMES FROM", FontId::Bold, 13.0, x, y, AlignX::Left, GOLD, w);
            y += 24.0;
            if sheet.damage_sources.is_empty() {
                put(ui_text, "Base damage only, so far.", FontId::Regular, 13.0, x, y, AlignX::Left, MUTED, w);
            }
            let best = sheet
                .damage_sources
                .iter()
                .fold(1.5f32, |m, (_, v)| m.max(*v));
            for (name, mult) in &sheet.damage_sources {
                put(ui_text, name, FontId::Regular, 13.0, x, y, AlignX::Left, TEXT, 112.0);
                let bar_x = r.x + (x + 116.0) * s;
                let room = (w - 116.0 - 56.0) * s;
                let share = ((mult - 1.0).abs() / (best - 1.0)).clamp(0.04, 1.0);
                ui_alpha.panel(
                    bar_x,
                    top - (y + 3.0) * s,
                    room * share,
                    6.0 * s,
                    2.0 * s,
                    linear_rgba(if *mult >= 1.0 { ACCENT } else { [215, 100, 120] }, 220, 1.0),
                );
                put(ui_text, &format!("x{mult:.2}"), FontId::Bold, 13.5, x + w, y, AlignX::Right, TEXT, 52.0);
                y += if compact { 24.0 } else { 20.0 };
            }
            if !compact {
                let x = 312.0;
                let w = width - x - 18.0;
                put(ui_text, "BUILD", FontId::Bold, 13.0, x, 68.0, AlignX::Left, GOLD, w);
                let row_h = (432.0 / status.build.len().max(1) as f32).min(22.0);
                for (i, row) in status.build.iter().enumerate() {
                    let y = 94.0 + i as f32 * row_h;
                    Self::build_row(&put, ui_text, row, x, y, row_h, w);
                }
            }
        }
        if status.build.is_empty() && (!compact || self.build_page) {
            let (x, y) = if compact { (18.0, 82.0) } else { (312.0, 94.0) };
            put(ui_text, "No mutations yet.", FontId::Regular, 13.0, x, y, AlignX::Left, MUTED, 260.0);
        }
    }

    /// Name, level and effect on one line, `w` design units wide.
    #[allow(clippy::type_complexity)]
    fn build_row(
        put: &dyn Fn(&mut TextBatch, &str, FontId, f32, f32, f32, AlignX, [u8; 3], f32),
        text: &mut TextBatch,
        row: &BuildRow,
        x: f32,
        y: f32,
        row_h: f32,
        w: f32,
    ) {
        let px = (row_h * 0.82).clamp(10.0, 13.0);
        let name_w = (w * 0.36).min(128.0);
        put(text, row.name, FontId::Bold, px, x, y, AlignX::Left, row.accent, name_w);
        put(text, &row.level, FontId::Bold, px, x + name_w + 44.0, y, AlignX::Right, TEXT, 44.0);
        let ex = name_w + 52.0;
        put(text, &row.effect, FontId::Regular, px, x + ex, y, AlignX::Left, MUTED, w - ex);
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
    /// Stardust earned by this run and the new balance.
    pub stardust_gain: i32,
    pub stardust_total: i32,
    /// Mutations owned at the end of the run as (key, level).
    pub build: Vec<(String, u8)>,
    pub perfect_dodges: u32,
    pub bosses_defeated: i32,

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
            stardust_gain: 0,
            stardust_total: 0,
            build: Vec::new(),
            perfect_dodges: 0,
            bosses_defeated: 0,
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
        let cy = safe.y + safe.h * 0.5 - 245.0 * s;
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

        // Title sits above the run report panel.
        let a_title = self.stage(0.08, 0.35);
        ui_text.draw_hdr(
            "GAME OVER",
            FontId::Head,
            pt_px(42.0, s, 26.0),
            cx,
            cy + 236.0 * s - (1.0 - a_title) * rise,
            AlignX::Center,
            AlignY::Center,
            [255, 110, 125],
            1.15 * a_title,
            true,
        );

        // Report rows. Empty rows are left out, and the panel height follows the rows kept.
        let pad_x = 26.0 * s;
        let header_h = 128.0 * s;
        let tile_block_h = 72.0 * s;
        let row_h = 22.0 * s;
        let daily_row = if !self.daily_summary.is_empty() {
            Some((self.daily_summary.as_str(), self.daily_is_best))
        } else if !self.mutator_summary.is_empty() {
            Some((self.mutator_summary.as_str(), false))
        } else {
            None
        };
        let dust_row = self.stardust_gain > 0 || self.stardust_total > 0;
        let new_high_row = self.is_new_high;
        let near_lines: Vec<String> = self.near.iter().take(2).cloned().collect();
        let mut rows_h = header_h + tile_block_h;
        if !self.build.is_empty() {
            rows_h += 32.0 * s;
        }
        if daily_row.is_some() {
            rows_h += row_h;
        }
        if new_high_row {
            rows_h += row_h;
        }
        if dust_row {
            rows_h += row_h + 6.0 * s;
        }
        if !self.achievements.is_empty() {
            rows_h += row_h;
        }
        if self.save_notice.is_some() {
            rows_h += row_h;
        }
        if self.final_hit.is_some() {
            // The hit line and the tip line.
            rows_h += row_h * 2.0;
        }
        rows_h += near_lines.len() as f32 * 18.0 * s;
        let panel_h = rows_h + 30.0 * s;
        let pw = (620.0 * s).min(w - 40.0 * s);
        let a_panel = self.stage(0.20, 0.45);
        let ptop = cy + 196.0 * s - (1.0 - a_panel) * rise;
        let panel = UiRect::new(cx - pw * 0.5, ptop - panel_h, pw, panel_h);
        draw_panel(ui_alpha, panel, 16.0 * s, 1.6 * s, PANEL, (225.0 * a_panel) as u8, ACCENT, (120.0 * a_panel) as u8, 8.0 * s);
        let a_rows = self.stage(0.40, 0.80);
        let alpha_rows = (255.0 * a_rows) as u8;

        // Header: RUN REPORT label, grade badge, score and rank.
        let label_y = ptop - 16.0 * s;
        ui_text.draw(
            "RUN REPORT",
            FontId::Bold,
            pt_px(11.5, s, 10.5),
            cx,
            label_y,
            AlignX::Center,
            AlignY::Center,
            ACCENT,
            (240.0 * a_panel) as u8,
            true,
        );
        ui_add.line(
            panel.x + pad_x,
            ptop - 28.0 * s,
            panel.x + panel.w - pad_x,
            ptop - 28.0 * s,
            1.0,
            linear_rgba(ACCENT, (110.0 * a_panel) as u8, 1.0),
        );

        // The grade stamps in: it starts large and faint, then settles at its final size.
        let a_grade = self.stage(0.30, 0.52);
        if a_grade > 0.0 {
            let grade = run_grade(
                self.wave,
                self.bosses_defeated,
                self.best_combo,
                self.perfect_dodges,
            );
            let grade_rgb = match grade {
                'S' => GOLD,
                'A' => [120, 235, 150],
                'B' => [120, 215, 255],
                'C' => [195, 160, 255],
                _ => [255, 140, 105],
            };
            let k = 1.0 - a_grade;
            let stamp = if reduce_motion { 1.0 } else { 1.0 + 0.9 * k * k };
            let gx = panel.x + pad_x + 46.0 * s;
            let gy = ptop - 28.0 * s - 10.0 * s - 46.0 * s;
            let gr = 46.0 * s * stamp;
            ui_alpha.circle(gx, gy, gr, linear_rgba(grade_rgb, (255.0 * a_grade) as u8, 1.0));
            ui_alpha.ring(gx, gy, gr, gr, 2.5 * s, linear_rgba(GOLD, (255.0 * a_grade) as u8, 1.0));
            ui_add.glow(gx, gy, gr * 1.5, 2.0, linear_rgba(grade_rgb, (90.0 * a_grade) as u8, 1.2));
            ui_text.draw(
                grade.to_string(),
                FontId::Head,
                pt_px(40.0 * stamp, s, 30.0),
                gx,
                gy,
                AlignX::Center,
                AlignY::Center,
                [18, 20, 30],
                (255.0 * a_grade) as u8,
                false,
            );
        }

        let text_x = panel.x + pad_x + 104.0 * s;
        let text_w = panel.x + panel.w - pad_x - text_x;
        let inner_w = panel.w - 2.0 * pad_x;
        let shown_score = ((self.score as f32) * self.stage(0.22, 0.72)).round() as i32;
        let a_score = self.stage(0.18, 0.50);
        let score_y = ptop - 56.0 * s;
        ui_text.draw_hdr(
            format!("Score: {}", format_score_commas(shown_score)),
            FontId::Head,
            pt_px(26.0, s, 17.0),
            text_x,
            score_y,
            AlignX::Left,
            AlignY::Center,
            GOLD,
            1.05 * a_score,
            true,
        );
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
        ui_text.draw(
            format!("RANK {rank_txt}"),
            FontId::Bold,
            pt_px(12.0, s, 10.0),
            text_x,
            ptop - 80.0 * s,
            AlignX::Left,
            AlignY::Center,
            if self.rank == 1 && self.is_new_high {
                GOLD
            } else {
                MUTED
            },
            (235.0 * a_score) as u8,
            true,
        );
        let wave_line = format!("Wave {} reached", self.wave);
        ui_text.draw(
            fit_line_to_width(&wave_line, pt_px(12.5, s, 10.0), text_w, true),
            FontId::Bold,
            pt_px(12.5, s, 10.0),
            text_x,
            ptop - 102.0 * s,
            AlignX::Left,
            AlignY::Center,
            TEXT,
            (245.0 * a_score) as u8,
            true,
        );

        // Stat tiles: five readable tiles (labels at least 11 px).
        let mut cursor = ptop - header_h - 6.0 * s;
        let a_stats = self.stage(0.38, 0.75);
        let total_sec = self.survived_s.max(0.0) as u32;
        let tiles: [(&str, String); 5] = [
            ("TIME", format!("{}:{:02}", total_sec / 60, total_sec % 60)),
            ("KILLS", format_score_commas(self.kills)),
            ("BOSSES", self.bosses_defeated.to_string()),
            ("COMBO", format!("{:.1}x", self.best_combo)),
            ("DODGES", self.perfect_dodges.to_string()),
        ];
        let tile_gap = 8.0 * s;
        let tile_h = 52.0 * s;
        let tile_w = (panel.w - 2.0 * pad_x - tile_gap * 4.0) / 5.0;
        let mut tx = panel.x + pad_x;
        let ty = cursor - tile_h;
        for (label, value) in tiles.iter() {
            draw_panel(
                ui_alpha,
                UiRect::new(tx, ty, tile_w, tile_h),
                8.0 * s,
                1.4 * s,
                BACKGROUND,
                (200.0 * a_stats) as u8,
                ACCENT,
                (120.0 * a_stats) as u8,
                0.0,
            );
            let lx = tx + tile_w * 0.5;
            ui_text.draw(
                *label,
                FontId::Bold,
                pt_px(8.5, s, 8.5),
                lx,
                ty + tile_h * 0.76,
                AlignX::Center,
                AlignY::Center,
                MUTED,
                (235.0 * a_stats) as u8,
                true,
            );
            ui_text.draw_hdr(
                value.clone(),
                FontId::Head,
                pt_px(16.0, s, 12.0),
                lx,
                ty + tile_h * 0.36,
                AlignX::Center,
                AlignY::Center,
                TEXT,
                1.0 * a_stats,
                true,
            );
            tx += tile_w + tile_gap;
        }
        cursor = ty - 14.0 * s;

        // Build chips: the mutations this run ended with.
        if !self.build.is_empty() {
            let a_build = self.stage(0.44, 0.78);
            let chip_px = pt_px(10.5, s, 9.0);
            let chip_h = 20.0 * s;
            let gap = 6.0 * s;
            let max_w = panel.w - 2.0 * pad_x;
            let mut chips: Vec<(String, [u8; 3], f32)> = Vec::new();
            let mut total = 0.0;
            let mut hidden = 0usize;
            for (key, level) in &self.build {
                let (title, accent) = match mutation_def(key) {
                    Some(def) => (def.title.to_string(), def.accent),
                    None => (key.clone(), MUTED),
                };
                let label = if *level > 1 {
                    format!("{title} x{level}")
                } else {
                    title
                };
                let cw = estimate_text_w(&label, chip_px, true) + 16.0 * s;
                let step = if chips.is_empty() { cw } else { cw + gap };
                if total + step > max_w {
                    hidden += 1;
                    continue;
                }
                total += step;
                chips.push((label, accent, cw));
            }
            if hidden > 0 {
                let label = format!("+{hidden} more");
                let cw = estimate_text_w(&label, chip_px, true) + 16.0 * s;
                total += if chips.is_empty() { cw } else { cw + gap };
                chips.push((label, MUTED, cw));
            }
            let chip_y = cursor - 6.0 * s - chip_h;
            let mut x = cx - total * 0.5;
            for (label, accent, cw) in &chips {
                draw_chip(
                    ui_alpha,
                    ui_text,
                    UiRect::new(x, chip_y, *cw, chip_h),
                    label,
                    true,
                    false,
                    *accent,
                    chip_px,
                    s,
                    a_build,
                );
                x += cw + gap;
            }
            cursor = chip_y - 12.0 * s;
        }

        // Row helper: one centred line at `cursor`, then the cursor moves down.
        let mut row = |cursor: &mut f32, text: &str, px: f32, font: FontId, rgb: [u8; 3], alpha: u8| {
            ui_text.draw(
                fit_line_to_width(text, px, inner_w, font == FontId::Bold),
                font,
                px,
                cx,
                *cursor - row_h * 0.5,
                AlignX::Center,
                AlignY::Center,
                rgb,
                alpha,
                true,
            );
            *cursor -= row_h;
        };

        if new_high_row {
            let crown_y = cursor - row_h * 0.5;
            draw_icon(
                IconId::HudNewHigh,
                cx - 104.0 * s,
                crown_y,
                9.0 * s,
                [255, 224, 100],
                a_rows,
                self.reveal_t,
                reduce_motion,
                ui_alpha,
                ui_add,
            );
            row(&mut cursor, "NEW HIGH SCORE!", pt_px(14.0, s, 11.0), FontId::Head, [255, 224, 100], alpha_rows);
        }
        if let Some((text, best)) = daily_row {
            let rgb = if best { GOLD } else { MUTED };
            row(&mut cursor, text, pt_px(11.5, s, 9.5), FontId::Bold, rgb, alpha_rows);
        }
        if let Some((source, damage)) = self.final_hit {
            row(
                &mut cursor,
                &format!("Hit by {source} for {damage} hull damage"),
                pt_px(11.5, s, 9.5),
                FontId::Bold,
                TEXT,
                alpha_rows,
            );
            let tip = match source {
                "tank death blast" | "volatile elite blast" => {
                    "Back away before the final shot to avoid the blast."
                }
                "boss contact" | "enemy contact" | "boost ram contact" => {
                    "Dash across the attack path before the ships collide."
                }
                "enemy bomb" => "Leave the rings sideways; a carpet walks along your path.",
                "enemy laser" | "thunder line" | "phalanx spear" => {
                    "Cross the warning line as soon as the aim locks."
                }
                "ground shockwave" => "Dash through a shockwave ring as it reaches you.",
                "acid pool" => "Acid circles warn before they arm. Turn away from them.",
                "fire trail" => "Cross a charger's lane early and stay off its burning road.",
                "eclipse totality" => "Steer against the pull and stay in the bright wedge.",
                "enemy projectile" => "Strafe across incoming fire. Dash through tight volleys.",
                _ => "Leave the marked area before impact. Save a dash for the exit.",
            };
            row(&mut cursor, tip, pt_px(11.5, s, 9.5), FontId::Bold, ACCENT, alpha_rows);
        }
        if !self.achievements.is_empty() {
            let line = fit_names_line("UNLOCKED: ", &self.achievements, pt_px(11.5, s, 9.5), inner_w);
            row(&mut cursor, &line, pt_px(11.5, s, 9.5), FontId::Bold, GOLD, alpha_rows);
        }
        if let Some(notice) = self.save_notice {
            row(&mut cursor, notice, pt_px(11.5, s, 9.5), FontId::Bold, [255, 180, 120], alpha_rows);
        }

        // Stardust row: what this run earned and what is left to spend.
        if dust_row {
            let a_dust = self.stage(0.40, 0.80);
            let shown_dust = (self.stardust_gain as f32 * self.stage(0.40, 0.80)).round() as i32;
            let dust_txt = format!(
                "+{} Stardust  ·  total {}  ·  spend it in the Hangar",
                format_score_commas(shown_dust),
                format_score_commas(self.stardust_total)
            );
            row(&mut cursor, &dust_txt, pt_px(12.5, s, 10.0), FontId::Bold, GOLD, (255.0 * a_dust) as u8);
            cursor -= 6.0 * s;
        }

        for line in &near_lines {
            let near_px = pt_px(11.0, s, 9.0);
            let text = format!("Almost there: {line}");
            ui_text.draw(
                fit_line_to_width(&text, near_px, inner_w, true),
                FontId::Regular,
                near_px,
                cx,
                cursor - 9.0 * s,
                AlignX::Center,
                AlignY::Center,
                MUTED,
                alpha_rows,
                true,
            );
            cursor -= 18.0 * s;
        }

        // Action buttons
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
    }
}

/// Letter grade for a finished run. Up to 110 points: waves (40), bosses (40), combo (20) and
/// perfect dodges (10). Pure so the report and its tests agree.
pub fn run_grade(wave: i32, bosses: i32, best_combo: f32, perfect_dodges: u32) -> char {
    let wave_pts = wave.clamp(1, 20) as f32 * 2.0;
    let boss_pts = bosses.clamp(0, 4) as f32 * 10.0;
    let combo_pts = (best_combo - 1.0).clamp(0.0, 4.0) * 5.0;
    let dodge_pts = perfect_dodges.min(10) as f32;
    match wave_pts + boss_pts + combo_pts + dodge_pts {
        t if t >= 90.0 => 'S',
        t if t >= 70.0 => 'A',
        t if t >= 50.0 => 'B',
        t if t >= 30.0 => 'C',
        _ => 'D',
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
        assert!(egg.what.contains("acid pool"));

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
