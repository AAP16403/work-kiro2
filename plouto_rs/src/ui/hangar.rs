use std::path::Path;

use crate::input::glyphs::InputDevice;
use crate::render::icons::{draw_icon, IconId};
use crate::render::models3d::{Hull, Look};
use crate::render::player_art::draw_ship_preview;
use crate::render::sdf::{linear_rgba, mix_rgb, SdfBatch};
use crate::render::text::{AlignX, AlignY, FontId, FontPack, TextBatch};
use crate::save::progress::{
    goal_progress, load_progress, loadout, mastery_level, mastery_xp, save_progress,
    ship_is_unlocked, variant_is_unlocked, ProgressData,
};
use crate::sim::achievements::{
    progress_of, shown_description, shown_name, AchCategory, AchCondition, AchTotals,
    AchievementDef, RunStats, ACHIEVEMENTS,
};
use crate::sim::archetypes::scaled_archetype_max_hp;
use crate::sim::config::PLAYER_HP;
use crate::sim::meta::{BRANCH_NAMES, META_COUNT, META_UPGRADES};
use crate::sim::ships::{self, level_for_xp, Rule, ShipDef, MASTERY_XP, SHIPS, VARIANT_LEVEL};
use crate::ui::hud::format_score_commas;
use crate::sim::skins::{palette_for, TRIM_GOLD};
use crate::ui::theme::{
    draw_button, draw_chip, draw_panel, pt_px, ui_scale, ui_scale_cap, ButtonStyle, UiRect, ACCENT,
    BACKGROUND, DANGER, GOLD, MUTED, PANEL, SUCCESS, TEXT,
};

const MESSAGE_SECONDS: f32 = 3.0;
const ROW_H: f32 = 82.0;
const ROW_GAP: f32 = 10.0;
const SHAKE_SECONDS: f32 = 0.3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HangarTab {
    Ships,
    Upgrades,
    Achievements,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavDir {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HangarAction {
    None,
    Back,
    Moved,
    /// Ship id and variant id.
    Equipped(String, String),
    /// An upgrade was bought, or all were refunded.
    Bought(String),
    LockedRefused,
}

pub fn grid_step(cursor: usize, dir: NavDir, count: usize, cols: usize) -> usize {
    if count == 0 || cols == 0 {
        return 0;
    }
    let c = cursor.min(count - 1);
    match dir {
        NavDir::Left => {
            if c % cols > 0 {
                c - 1
            } else {
                c
            }
        }
        NavDir::Right => {
            if c + 1 < count && (c % cols) + 1 < cols {
                c + 1
            } else {
                c
            }
        }
        NavDir::Up => {
            if c >= cols {
                c - cols
            } else {
                c
            }
        }
        NavDir::Down => {
            if c + cols < count {
                c + cols
            } else {
                c
            }
        }
    }
}

pub fn page_step(page: usize, delta: isize, total_pages: usize) -> usize {
    if total_pages == 0 {
        return 0;
    }
    ((page as isize) + delta).rem_euclid(total_pages as isize) as usize
}

fn moved(yes: bool) -> HangarAction {
    if yes {
        HangarAction::Moved
    } else {
        HangarAction::None
    }
}

/// Upgrade indices of one branch, top to bottom.
fn branch_nodes(branch: usize) -> impl Iterator<Item = usize> {
    (0..META_COUNT).filter(move |&i| META_UPGRADES[i].branch as usize == branch)
}

/// Cursor movement in the upgrade tree. `META_COUNT` is the Respec button under it.
fn tree_step(cursor: usize, dir: NavDir) -> usize {
    if cursor >= META_COUNT {
        return match dir {
            NavDir::Up | NavDir::Left => branch_nodes(2).last().unwrap_or(0),
            _ => cursor,
        };
    }
    let branch = META_UPGRADES[cursor].branch as usize;
    let column: Vec<usize> = branch_nodes(branch).collect();
    let row = column.iter().position(|&i| i == cursor).unwrap_or(0);
    let across = |b: usize| {
        let other: Vec<usize> = branch_nodes(b).collect();
        other[row.min(other.len() - 1)]
    };
    match dir {
        NavDir::Up => column[row.saturating_sub(1)],
        NavDir::Down => column.get(row + 1).copied().unwrap_or(META_COUNT),
        NavDir::Left if branch > 0 => across(branch - 1),
        NavDir::Right if branch < 2 => across(branch + 1),
        _ => cursor,
    }
}

struct HangarLayout {
    s: f32,
    panel: UiRect,
    area: UiRect,
    btn_ships: UiRect,
    btn_upgrades: UiRect,
    btn_ach: UiRect,
    btn_back: UiRect,
    btn_prev: UiRect,
    btn_next: UiRect,
    ship_rows: Vec<UiRect>,
    preview: UiRect,
    variant_cards: Vec<UiRect>,
    stats: UiRect,
    upgrade_nodes: Vec<UiRect>,
    branch_heads: Vec<UiRect>,
    respec: UiRect,
    ach_per_page: usize,
    ach_page_count: usize,
}

pub struct HangarScreen {
    pub tab: HangarTab,
    pub input_device: InputDevice,
    /// Ship shown on the Ships tab, or upgrade on the Upgrades tab (`META_COUNT` is Respec).
    pub cursor: usize,
    /// Variant card shown on the Ships tab.
    pub variant_cursor: usize,
    pub ach_page: usize,
    pub progress: ProgressData,
    t: f32,
    message: String,
    message_color: [u8; 3],
    message_left: f32,
    /// Seconds left of the failed-purchase shake on the cursor card.
    shake_left: f32,
    reduce_motion: bool,
    /// Respec was pressed once and waits for the second press.
    respec_armed: bool,

    btn_ships: ButtonStyle,
    btn_upgrades: ButtonStyle,
    btn_ach: ButtonStyle,
    btn_back: ButtonStyle,
    btn_prev: ButtonStyle,
    btn_next: ButtonStyle,

    hovered_pos: [f32; 2],
    has_pointer: bool,
}

impl Default for HangarScreen {
    fn default() -> Self {
        Self::new()
    }
}

/// Share of the way from the current mastery level to the next one.
pub fn level_fraction(xp: i32) -> f32 {
    let level = level_for_xp(xp) as usize;
    if level >= MASTERY_XP.len() {
        return 1.0;
    }
    let (from, to) = (MASTERY_XP[level - 1], MASTERY_XP[level]);
    ((xp - from) as f32 / (to - from) as f32).clamp(0.0, 1.0)
}

/// A rounded progress bar.
pub fn draw_bar(sdf: &mut SdfBatch, r: UiRect, frac: f32, color: [u8; 3], alpha: f32) {
    let a = |v: f32| (v * alpha.clamp(0.0, 1.0)) as u8;
    sdf.panel(r.x, r.y, r.w, r.h, r.h * 0.5, linear_rgba([30, 44, 66], a(230.0), 1.0));
    if frac > 0.0 {
        let w = (r.w * frac.min(1.0)).max(r.h);
        sdf.panel(r.x, r.y, w, r.h, r.h * 0.5, linear_rgba(color, a(240.0), 1.0));
    }
}

/// Stats shown as bars, each as a ratio to the Vanguard.
fn stat_ratios(ship: &ShipDef, variant: usize) -> [(&'static str, f32); 5] {
    let a = ships::stats(ship, variant);
    let v = &ship.variants[variant];
    let hull = scaled_archetype_max_hp(PLAYER_HP, &a) + a.starting_shield;
    [
        ("HULL", hull as f32 / PLAYER_HP as f32),
        ("DAMAGE", a.damage_mult * v.damage),
        ("FIRE RATE", 1.0 / a.fire_rate_mult),
        ("SPEED", a.speed_mult),
        ("CRIT", if v.rule == Rule::Ram { 0.0 } else { 1.0 + a.crit_chance_bonus * 4.0 }),
    ]
}

impl HangarScreen {
    pub fn new() -> Self {
        Self {
            input_device: InputDevice::default(),
            tab: HangarTab::Ships,
            cursor: 0,
            variant_cursor: 0,
            ach_page: 0,
            progress: ProgressData::default(),
            t: 0.0,
            message: String::new(),
            message_color: MUTED,
            message_left: 0.0,
            shake_left: 0.0,
            reduce_motion: false,
            respec_armed: false,
            btn_ships: ButtonStyle::new("Ships", PANEL, ACCENT),
            btn_upgrades: ButtonStyle::new("Upgrades", PANEL, ACCENT),
            btn_ach: ButtonStyle::new("Achievements", PANEL, ACCENT),
            btn_back: ButtonStyle::new("Back", [90, 110, 145], ACCENT),
            btn_prev: ButtonStyle::new("Prev", PANEL, ACCENT),
            btn_next: ButtonStyle::new("Next", PANEL, ACCENT),
            hovered_pos: [0.0, 0.0],
            has_pointer: false,
        }
    }

    pub fn open(&mut self, progress_path: &Path) {
        self.progress = load_progress(progress_path);
        self.reset_on_open();
    }

    pub fn open_with_progress(&mut self, progress: ProgressData) {
        self.progress = progress;
        self.reset_on_open();
    }

    fn reset_on_open(&mut self) {
        self.message.clear();
        self.message_left = 0.0;
        self.ach_page = 0;
        self.respec_armed = false;
        self.sync_cursor_for_tab();
    }

    fn sync_cursor_for_tab(&mut self) {
        match self.tab {
            HangarTab::Ships => {
                let (ship, variant) = loadout(&self.progress);
                self.cursor = SHIPS.iter().position(|s| s.id == ship.id).unwrap_or(0);
                self.variant_cursor = variant;
            }
            HangarTab::Upgrades => self.cursor = 0,
            HangarTab::Achievements => {}
        }
    }

    pub fn set_tab(&mut self, tab: HangarTab) {
        if self.tab != tab {
            self.tab = tab;
            self.respec_armed = false;
            self.sync_cursor_for_tab();
        }
    }

    fn flash(&mut self, msg: impl Into<String>, color: [u8; 3]) {
        self.message = msg.into();
        self.message_color = color;
        self.message_left = MESSAGE_SECONDS;
    }

    fn viewed_ship(&self) -> &'static ShipDef {
        &SHIPS[self.cursor.min(SHIPS.len() - 1)]
    }

    /// Looks at a ship, on its equipped variant when it is the equipped ship.
    fn view_ship(&mut self, index: usize) {
        self.cursor = index.min(SHIPS.len() - 1);
        let (ship, variant) = loadout(&self.progress);
        self.variant_cursor = if ship.id == SHIPS[self.cursor].id { variant } else { 0 };
    }

    /// Equips a ship and variant when both are unlocked.
    pub fn choose(
        &mut self,
        ship_id: &str,
        variant: usize,
        progress_path: Option<&Path>,
    ) -> HangarAction {
        let ship = ships::ship(ship_id);
        let variant = variant.min(ship.variants.len() - 1);
        if !ship_is_unlocked(&self.progress, ship) {
            self.flash(format!("{} is locked. {}", ship.name, ship.goal.text()), DANGER);
            return HangarAction::LockedRefused;
        }
        if !variant_is_unlocked(&self.progress, ship, variant) {
            self.flash(
                format!(
                    "Reach {} mastery {} to fly {}",
                    ship.name, VARIANT_LEVEL[variant], ship.variants[variant].name
                ),
                DANGER,
            );
            return HangarAction::LockedRefused;
        }
        let id = ship.variants[variant].id;
        self.progress.selected_ship = ship.id.to_string();
        self.progress.selected_variant = id.to_string();
        if let Some(p) = progress_path {
            save_progress(p, &self.progress);
        }
        self.flash(
            format!("{} · {} equipped", ship.name, ship.variants[variant].name),
            SUCCESS,
        );
        HangarAction::Equipped(ship.id.to_string(), id.to_string())
    }

    fn fresh_data(&self, progress_path: Option<&Path>) -> ProgressData {
        match progress_path {
            Some(p) if p.is_file() => load_progress(p),
            _ => self.progress.clone(),
        }
    }

    /// Buys the next level of permanent upgrade `idx`. The file is reloaded first so Stardust
    /// earned or spent elsewhere since the screen opened is never overwritten.
    fn buy_upgrade(&mut self, idx: usize, progress_path: Option<&Path>) -> HangarAction {
        self.respec_armed = false;
        let Some(def) = META_UPGRADES.get(idx) else {
            return HangarAction::None;
        };
        let mut data = self.fresh_data(progress_path);
        let Some(cost) = data.meta.next_cost(idx) else {
            self.progress = data;
            self.flash(format!("{} is already maxed", def.name), DANGER);
            return HangarAction::LockedRefused;
        };
        let mut stardust = data.stardust;
        if !data.meta.try_buy(idx, &mut stardust) {
            let need = (cost - data.stardust).max(1);
            self.progress = data;
            self.flash(format!("Need {need} more Stardust"), DANGER);
            if !self.reduce_motion {
                self.shake_left = SHAKE_SECONDS;
            }
            return HangarAction::LockedRefused;
        }
        data.stardust = stardust;
        self.progress = data;
        if let Some(p) = progress_path {
            save_progress(p, &self.progress);
        }
        let level = self.progress.meta.level(idx);
        self.flash(format!("{} level {level}", def.name), SUCCESS);
        HangarAction::Bought(def.key.to_string())
    }

    /// Sells every upgrade back for its full price. Takes two presses.
    pub fn respec(&mut self, progress_path: Option<&Path>) -> HangarAction {
        let mut data = self.fresh_data(progress_path);
        if data.meta.refund_value() == 0 {
            self.progress = data;
            self.flash("Nothing to refund yet", MUTED);
            return HangarAction::LockedRefused;
        }
        if !self.respec_armed {
            self.respec_armed = true;
            self.flash(
                format!(
                    "Press again to sell all upgrades for {} Stardust",
                    format_score_commas(data.meta.refund_value())
                ),
                GOLD,
            );
            return HangarAction::Moved;
        }
        self.respec_armed = false;
        let back = data.meta.respec(&mut data.stardust);
        self.progress = data;
        if let Some(p) = progress_path {
            save_progress(p, &self.progress);
        }
        self.flash(format!("{} Stardust refunded", format_score_commas(back)), SUCCESS);
        HangarAction::Bought("respec".to_string())
    }

    pub fn update(&mut self, dt: f32, view_w: u32, view_h: u32, reduce_motion: bool) {
        self.reduce_motion = reduce_motion;
        if reduce_motion {
            self.shake_left = 0.0;
        }
        self.shake_left = (self.shake_left - dt).max(0.0);
        if !reduce_motion {
            self.t += dt;
        }
        if self.message_left > 0.0 {
            self.message_left = (self.message_left - dt).max(0.0);
            if self.message_left <= 0.0 {
                self.message.clear();
                self.respec_armed = false;
            }
        }
        let layout = self.compute_layout(view_w, view_h);
        // A resize can shrink the page count; keep the stored page inside it so Prev/Next
        // step from the page the player actually sees.
        self.ach_page = self.clamped_ach_page(&layout);
        let [mx, my] = self.hovered_pos;
        let on_ach = self.tab == HangarTab::Achievements;
        self.btn_ships.selected = self.tab == HangarTab::Ships;
        self.btn_upgrades.selected = self.tab == HangarTab::Upgrades;
        self.btn_ach.selected = on_ach;
        let pointer = self.has_pointer;
        for (btn, rect) in [
            (&mut self.btn_ships, layout.btn_ships),
            (&mut self.btn_upgrades, layout.btn_upgrades),
            (&mut self.btn_ach, layout.btn_ach),
            (&mut self.btn_back, layout.btn_back),
        ] {
            btn.update_hover(pointer && rect.contains(mx, my), dt, reduce_motion);
        }
        self.btn_prev.alpha = if on_ach { 1.0 } else { 0.0 };
        self.btn_next.alpha = if on_ach { 1.0 } else { 0.0 };
        self.btn_prev.update_hover(
            on_ach && self.has_pointer && layout.btn_prev.contains(mx, my),
            dt,
            reduce_motion,
        );
        self.btn_next.update_hover(
            on_ach && self.has_pointer && layout.btn_next.contains(mx, my),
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
        progress_path: Option<&Path>,
    ) -> HangarAction {
        self.hovered_pos = [x, y];
        self.has_pointer = true;
        let layout = self.compute_layout(view_w, view_h);
        if layout.btn_back.contains(x, y) {
            return HangarAction::Back;
        }
        for (rect, tab) in [
            (layout.btn_ships, HangarTab::Ships),
            (layout.btn_upgrades, HangarTab::Upgrades),
            (layout.btn_ach, HangarTab::Achievements),
        ] {
            if rect.contains(x, y) {
                self.set_tab(tab);
                return HangarAction::None;
            }
        }
        match self.tab {
            HangarTab::Ships => {
                if let Some(i) = layout.ship_rows.iter().position(|r| r.contains(x, y)) {
                    self.view_ship(i);
                    return HangarAction::Moved;
                }
                if let Some(i) = layout.variant_cards.iter().position(|r| r.contains(x, y)) {
                    self.variant_cursor = i;
                    return self.choose(self.viewed_ship().id, i, progress_path);
                }
            }
            HangarTab::Upgrades => {
                if layout.respec.contains(x, y) {
                    self.cursor = META_COUNT;
                    return self.respec(progress_path);
                }
                if let Some(i) = layout.upgrade_nodes.iter().position(|r| r.contains(x, y)) {
                    self.cursor = i;
                    return self.buy_upgrade(i, progress_path);
                }
            }
            HangarTab::Achievements => {
                for (rect, delta) in [(layout.btn_prev, -1), (layout.btn_next, 1)] {
                    if rect.contains(x, y) {
                        let page = self.clamped_ach_page(&layout);
                        self.ach_page = page_step(page, delta, layout.ach_page_count);
                        return HangarAction::Moved;
                    }
                }
            }
        }
        HangarAction::None
    }

    pub fn on_nav(
        &mut self,
        dir: Option<NavDir>,
        activate: bool,
        toggle_tab: bool,
        back: bool,
        view_w: u32,
        view_h: u32,
        progress_path: Option<&Path>,
    ) -> HangarAction {
        if back {
            return HangarAction::Back;
        }
        if toggle_tab {
            self.set_tab(match self.tab {
                HangarTab::Ships => HangarTab::Upgrades,
                HangarTab::Upgrades => HangarTab::Achievements,
                HangarTab::Achievements => HangarTab::Ships,
            });
            return HangarAction::Moved;
        }
        // Keys take over from the pointer's hover.
        if dir.is_some() || activate {
            self.has_pointer = false;
        }
        match self.tab {
            HangarTab::Ships => {
                if let Some(d) = dir {
                    let before = (self.cursor, self.variant_cursor);
                    match d {
                        NavDir::Up => self.view_ship(self.cursor.saturating_sub(1)),
                        NavDir::Down => self.view_ship(self.cursor + 1),
                        NavDir::Left => self.variant_cursor = self.variant_cursor.saturating_sub(1),
                        NavDir::Right => self.variant_cursor = (self.variant_cursor + 1).min(3),
                    }
                    return moved(before != (self.cursor, self.variant_cursor));
                }
                if activate {
                    return self.choose(self.viewed_ship().id, self.variant_cursor, progress_path);
                }
            }
            HangarTab::Upgrades => {
                if let Some(d) = dir {
                    let before = self.cursor;
                    self.cursor = tree_step(self.cursor, d);
                    self.respec_armed &= self.cursor == before;
                    return moved(self.cursor != before);
                }
                if activate {
                    return if self.cursor >= META_COUNT {
                        self.respec(progress_path)
                    } else {
                        self.buy_upgrade(self.cursor, progress_path)
                    };
                }
            }
            HangarTab::Achievements => {
                if let Some(d) = dir {
                    let step = match d {
                        NavDir::Left | NavDir::Up => -1,
                        NavDir::Right | NavDir::Down => 1,
                    };
                    let layout = self.compute_layout(view_w, view_h);
                    let page = self.clamped_ach_page(&layout);
                    self.ach_page = page_step(page, step, layout.ach_page_count);
                    return HangarAction::Moved;
                }
            }
        }
        HangarAction::None
    }

    fn clamped_ach_page(&self, layout: &HangarLayout) -> usize {
        self.ach_page.min(layout.ach_page_count.saturating_sub(1))
    }

    fn compute_layout(&self, view_w: u32, view_h: u32) -> HangarLayout {
        let safe = crate::ui::theme::ui_safe_rect(view_w, view_h);
        let w = safe.w;
        let h = safe.h;
        let s = ui_scale_cap(ui_scale(view_w, view_h), 1.35)
            .min(h / 460.0)
            .min(w / 620.0);
        let cx = safe.x + w * 0.5;
        let title_y = safe.y + h - 40.0 * s;
        let sub_y = title_y - 38.0 * s;

        let pad = 16.0 * s;
        let panel_w = (w * 0.94).min(1220.0 * s);
        // Panel top sits clear of the subtitle, whose centre is 38 units below the title.
        let panel_top = sub_y - 20.0 * s;
        let panel_h = (panel_top - safe.y - 26.0 * s).min(760.0 * s).max(180.0);
        let panel_x = cx - panel_w * 0.5;
        let panel_y = (panel_top - panel_h).max(safe.y + 26.0 * s);
        let panel = UiRect::new(panel_x, panel_y, panel_w, panel_h);

        let btn_h = 44.0 * s;
        let top_row_y = panel_y + panel_h - pad - btn_h;
        let gap = 8.0 * s;
        let back_w = (140.0 * s).min(panel_w * 0.22);
        let avail_tabs = (panel_w - pad * 2.0 - back_w - gap * 3.0).max(260.0 * s);
        let ships_w = (130.0 * s).min(avail_tabs * 0.3);
        let upgrades_w = (146.0 * s).min(avail_tabs * 0.32);
        let ach_w = (176.0 * s).min(avail_tabs - ships_w - upgrades_w);
        let btn_ships = UiRect::new(panel_x + pad, top_row_y, ships_w, btn_h);
        let btn_upgrades = UiRect::new(btn_ships.x + btn_ships.w + gap, top_row_y, upgrades_w, btn_h);
        let btn_ach = UiRect::new(btn_upgrades.x + btn_upgrades.w + gap, top_row_y, ach_w, btn_h);
        let btn_back = UiRect::new(panel_x + panel_w - pad - back_w, top_row_y, back_w, btn_h);

        let band_h = 50.0 * s;
        let pg_h = 34.0 * s;
        let pg_w = 120.0 * s;
        let pg_y = panel_y + (band_h - pg_h) * 0.5;
        let btn_prev = UiRect::new(panel_x + pad, pg_y, pg_w, pg_h);
        let btn_next = UiRect::new(panel_x + panel_w - pad - pg_w, pg_y, pg_w, pg_h);

        let area_x = panel_x + pad;
        let area_y = panel_y + band_h;
        let area_w = panel_w - 2.0 * pad;
        let area_h = (top_row_y - 14.0 * s - area_y).max(120.0);
        let area = UiRect::new(area_x, area_y, area_w, area_h);

        // Ships tab uses the whole panel below the tabs: list, preview, variants and stats.
        let low = panel_y + 10.0 * s;
        let tall = top_row_y - 10.0 * s - low;
        let cg = 10.0 * s;
        let list_w = area_w * 0.19;
        let preview_w = area_w * 0.33;
        let row_h = ((tall - 5.0 * cg * 0.6) / 6.0).min(64.0 * s);
        let ship_rows = (0..SHIPS.len())
            .map(|i| {
                let y = low + tall - (i + 1) as f32 * row_h - i as f32 * cg * 0.6;
                UiRect::new(area_x, y, list_w, row_h)
            })
            .collect();
        let preview = UiRect::new(area_x + list_w + cg, low, preview_w, tall);
        let right_x = preview.x + preview_w + cg;
        let right_w = area_x + area_w - right_x;
        let stats_h = (tall * 0.30).min(120.0 * s);
        let stats = UiRect::new(right_x, low, right_w, stats_h);
        let card_w = (right_w - cg) * 0.5;
        let card_h = (tall - stats_h - cg * 2.0) * 0.5;
        let variant_cards = (0..4)
            .map(|i| {
                let x = right_x + (i % 2) as f32 * (card_w + cg);
                let y = low + tall - (i / 2 + 1) as f32 * card_h - (i / 2) as f32 * cg;
                UiRect::new(x, y, card_w, card_h)
            })
            .collect();

        // Upgrades tab: three branches side by side, each a chain from its header down.
        let col_w = (area_w - cg * 2.0) / 3.0;
        let head_h = 20.0 * s;
        let longest = (0..3).map(|b| branch_nodes(b).count()).max().unwrap_or(1) as f32;
        let link = 5.0 * s;
        let nodes_top = area_y + area_h - head_h - link;
        let node_h = ((nodes_top - low - 34.0 * s - link * (longest - 1.0)) / longest).min(62.0 * s);
        let branch_heads = (0..3)
            .map(|b| {
                let x = area_x + b as f32 * (col_w + cg);
                UiRect::new(x, area_y + area_h - head_h, col_w, head_h)
            })
            .collect();
        let mut upgrade_nodes = vec![UiRect::new(0.0, 0.0, 0.0, 0.0); META_COUNT];
        for b in 0..3 {
            for (row, i) in branch_nodes(b).enumerate() {
                let x = area_x + b as f32 * (col_w + cg);
                let y = nodes_top - (row + 1) as f32 * node_h - row as f32 * link;
                upgrade_nodes[i] = UiRect::new(x, y, col_w, node_h);
            }
        }
        let respec_w = 160.0 * s;
        let respec = UiRect::new(area_x + area_w - respec_w, low, respec_w, 28.0 * s);

        // Compute achievements pagination
        let rgap = ROW_GAP * s;
        let rh = ROW_H * s;
        let ach_per_page = (((area_h + rgap) / (rh + rgap)).floor() as usize).max(1);
        let ach_page_count = ((ACHIEVEMENTS.len() + ach_per_page - 1) / ach_per_page).max(1);

        HangarLayout {
            s,
            panel,
            area,
            btn_ships,
            btn_upgrades,
            btn_ach,
            btn_back,
            btn_prev,
            btn_next,
            ship_rows,
            preview,
            variant_cards,
            stats,
            upgrade_nodes,
            branch_heads,
            respec,
            ach_per_page,
            ach_page_count,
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
    ) {
        let l = self.compute_layout(view_w, view_h);
        let s = l.s;
        let w = view_w as f32;
        let h = view_h as f32;
        let cx = w * 0.5;

        // Veil over menu starfield
        ui_alpha.panel(0.0, 0.0, w, h, 0.0, linear_rgba(BACKGROUND, 195, 1.0));

        let title_y = h - 46.0 * s;
        ui_text.draw_hdr(
            "HANGAR",
            FontId::Head,
            pt_px(28.0, s, 18.0),
            cx,
            title_y,
            AlignX::Center,
            AlignY::Center,
            TEXT,
            1.0,
            true,
        );
        let sub = match self.tab {
            HangarTab::Ships => "Pick a ship and a variant. Flying a ship raises its mastery.",
            HangarTab::Upgrades => "Spend Stardust on upgrades that last. Daily Challenge ignores them.",
            HangarTab::Achievements => "Every achievement, and earned status across all runs.",
        };
        // The achievements page carries the won-run record.
        let record = (self.tab == HangarTab::Achievements)
            .then(|| crate::save::wins::WinRecord::of(&self.progress).line())
            .flatten();
        let sub = record.as_deref().unwrap_or(sub);
        ui_text.draw(
            sub,
            FontId::Regular,
            pt_px(13.0, s, 10.0),
            cx,
            title_y - 38.0 * s,
            AlignX::Center,
            AlignY::Center,
            MUTED,
            235,
            true,
        );

        // Main panel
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

        let tab_px = pt_px(14.5, s, 10.5);
        // The selected tab gets a deep blue fill so its white label stays readable.
        let tab_look = |btn: &ButtonStyle| {
            let mut look = btn.clone();
            if look.selected {
                look.base_col = [38, 96, 150];
                look.hover_col = [72, 150, 220];
            }
            look
        };
        draw_button(ui_alpha, ui_text, l.btn_ships, &tab_look(&self.btn_ships), tab_px, s);
        draw_button(ui_alpha, ui_text, l.btn_upgrades, &tab_look(&self.btn_upgrades), tab_px, s);
        draw_button(ui_alpha, ui_text, l.btn_ach, &tab_look(&self.btn_ach), tab_px, s);
        draw_button(ui_alpha, ui_text, l.btn_back, &self.btn_back, tab_px, s);

        match self.tab {
            HangarTab::Ships => self.draw_ships_tab(&l, ui_alpha, ui_add, ui_text, fonts),
            HangarTab::Upgrades => self.draw_upgrades_tab(&l, ui_alpha, ui_add, ui_text, fonts),
            HangarTab::Achievements => {
                self.draw_achievements_tab(&l, ui_alpha, ui_add, ui_text, fonts);
                let pg_px = pt_px(13.5, s, 10.0);
                draw_button(ui_alpha, ui_text, l.btn_prev, &self.btn_prev, pg_px, s);
                draw_button(ui_alpha, ui_text, l.btn_next, &self.btn_next, pg_px, s);
            }
        }

        // Footer bar / status flash
        let (footer_txt, footer_col) = if self.message_left > 0.0 && !self.message.is_empty() {
            (self.message.as_str(), self.message_color)
        } else {
            use HangarTab::{Achievements, Ships, Upgrades};
            use InputDevice::{Gamepad, KeyboardMouse, Touch};
            let keys = match (self.input_device, self.tab) {
                (KeyboardMouse, Ships) => {
                    "UP/DOWN ship  |  LEFT/RIGHT variant  |  ENTER equip  |  TAB upgrades  |  ESC back"
                }
                (KeyboardMouse, Upgrades) => "ARROWS move  |  ENTER buy  |  TAB achievements  |  ESC back",
                (KeyboardMouse, Achievements) => "ARROWS page  |  TAB ships  |  ESC back",
                (Gamepad, Ships) => "D-PAD ship and variant  |  A equip  |  RB upgrades  |  B back",
                (Gamepad, Upgrades) => "D-PAD move  |  A buy  |  RB achievements  |  B back",
                (Gamepad, Achievements) => "D-PAD page  |  RB ships  |  B back",
                (Touch, Ships) => "Tap a ship, then tap a variant to equip it.",
                (Touch, Upgrades) => "Tap an upgrade to buy it.",
                (Touch, Achievements) => "Tap Prev or Next to turn the page.",
            };
            (keys, MUTED)
        };
        let footer_pt = pt_px(11.5, s, 9.5);
        let footer_fit = fonts.fit_text(FontId::Regular, footer_pt, footer_txt, w - 40.0 * s);
        ui_text.draw(
            footer_fit,
            FontId::Regular,
            footer_pt,
            cx,
            18.0 * s,
            AlignX::Center,
            AlignY::Center,
            footer_col,
            245,
            true,
        );
    }

    fn draw_ships_tab(
        &self,
        l: &HangarLayout,
        ui_alpha: &mut SdfBatch,
        ui_add: &mut SdfBatch,
        ui_text: &mut TextBatch,
        fonts: &FontPack,
    ) {
        let s = l.s;
        let (equipped, equipped_variant) = loadout(&self.progress);
        let ship = self.viewed_ship();
        let shown = self.variant_cursor.min(3);
        let owned = ship_is_unlocked(&self.progress, ship);
        let accent = ship.base().accent;

        let mut line = |text: &str, font: FontId, px: f32, x: f32, y: f32, ax: AlignX, max: f32, rgb: [u8; 3]| {
            ui_text.draw(
                fonts.fit_text(font, px, text, max),
                font,
                px,
                x,
                y,
                ax,
                AlignY::Center,
                rgb,
                250,
                true,
            );
        };

        // Ship list.
        for (i, (rect, entry)) in l.ship_rows.iter().zip(&SHIPS).enumerate() {
            let here = i == self.cursor;
            let open = ship_is_unlocked(&self.progress, entry);
            let col = entry.base().accent;
            let hover = self.has_pointer && rect.contains(self.hovered_pos[0], self.hovered_pos[1]);
            draw_panel(
                ui_alpha,
                *rect,
                7.0 * s,
                if here { 2.2 } else { 1.0 },
                mix_rgb(PANEL, col, if here { 0.28 } else if hover { 0.18 } else { 0.07 }),
                230,
                if open { col } else { [82, 96, 118] },
                if here { 240 } else { 90 },
                if here { 4.0 * s } else { 0.0 },
            );
            let x = rect.x + 10.0 * s;
            let max = rect.w - 18.0 * s;
            line(
                entry.name,
                FontId::Head,
                pt_px(12.5, s, 9.5),
                x,
                rect.y + rect.h * 0.66,
                AlignX::Left,
                max,
                if open { TEXT } else { MUTED },
            );
            let (note, note_col) = if !open {
                ("Locked".to_string(), DANGER)
            } else if entry.id == equipped.id {
                (format!("Lv {} · Equipped", mastery_level(&self.progress, entry.id)), SUCCESS)
            } else {
                (format!("Lv {}", mastery_level(&self.progress, entry.id)), MUTED)
            };
            line(
                &note,
                FontId::Regular,
                pt_px(10.0, s, 8.0),
                x,
                rect.y + rect.h * 0.27,
                AlignX::Left,
                max,
                note_col,
            );
        }

        // Live preview with the mastery bar or the unlock goal under it.
        let p = l.preview;
        draw_panel(
            ui_alpha,
            p,
            10.0 * s,
            1.4,
            mix_rgb(PANEL, accent, 0.06),
            215,
            accent,
            110,
            0.0,
        );
        let mid = p.x + p.w * 0.5;
        let max = p.w - 20.0 * s;
        line(
            &format!("{} - {}", ship.name, ship.variants[shown].name),
            FontId::Head,
            pt_px(15.0, s, 11.0),
            mid,
            p.y + p.h - 18.0 * s,
            AlignX::Center,
            max,
            TEXT,
        );
        line(
            ship.base().role,
            FontId::Bold,
            pt_px(10.0, s, 8.0),
            mid,
            p.y + p.h - 36.0 * s,
            AlignX::Center,
            max,
            accent,
        );
        let (family_line, family_color) = crate::ui::families::ship_line(ship.id);
        line(
            &family_line,
            FontId::Regular,
            pt_px(10.0, s, 8.0),
            mid,
            p.y + p.h - 52.0 * s,
            AlignX::Center,
            max,
            family_color,
        );
        let xp = mastery_xp(&self.progress, ship.id);
        let level = level_for_xp(xp);
        let mut pal = palette_for(ship.variants[shown].look);
        if level >= ships::MASTERY_MAX_LEVEL {
            pal.accent = TRIM_GOLD;
        }
        let bottom = 72.0 * s;
        let room = p.h - 62.0 * s - bottom;
        let look = Look {
            hull: Hull::from_id(ship.id),
            variant: shown as u8,
            gold: level >= ships::MASTERY_MAX_LEVEL,
        };
        draw_ship_preview(
            look,
            ui_alpha,
            ui_add,
            mid,
            p.y + bottom + room * 0.48,
            (room / (52.0 * s)).min(p.w / (90.0 * s)).min(3.4) * s,
            self.t,
            true,
            !owned || !variant_is_unlocked(&self.progress, ship, shown),
            &pal,
        );
        let small = pt_px(10.5, s, 8.5);
        if owned {
            line(
                &format!("Mastery {level}"),
                FontId::Head,
                pt_px(12.0, s, 9.5),
                p.x + 12.0 * s,
                p.y + 54.0 * s,
                AlignX::Left,
                max * 0.5,
                if level >= ships::MASTERY_MAX_LEVEL { GOLD } else { TEXT },
            );
            let next = MASTERY_XP.get(level as usize);
            let count = next.map_or("MAX".to_string(), |n| format!("{xp} / {n} XP"));
            line(
                &count,
                FontId::Regular,
                small,
                p.x + p.w - 12.0 * s,
                p.y + 54.0 * s,
                AlignX::Right,
                max * 0.5,
                MUTED,
            );
            let bar = UiRect::new(p.x + 12.0 * s, p.y + 34.0 * s, p.w - 24.0 * s, 9.0 * s);
            draw_bar(ui_alpha, bar, level_fraction(xp), GOLD, 1.0);
            let reward = match next {
                Some(_) => format!("Next: {}", ships::reward_text(ship, level + 1)),
                None => "Gold trim earned".to_string(),
            };
            line(&reward, FontId::Regular, small, mid, p.y + 17.0 * s, AlignX::Center, max, ACCENT);
        } else {
            let (now, need) = goal_progress(&self.progress, ship.goal);
            let bar = UiRect::new(p.x + 12.0 * s, p.y + 34.0 * s, p.w - 24.0 * s, 9.0 * s);
            draw_bar(ui_alpha, bar, now as f32 / need.max(1) as f32, ACCENT, 1.0);
            let goal = format!("{}  ({} / {need})", ship.goal.text(), now.min(need));
            line(&goal, FontId::Regular, small, mid, p.y + 17.0 * s, AlignX::Center, max, TEXT);
        }

        // Stat bars against the Vanguard: the tick is the Vanguard's value.
        let st = l.stats;
        draw_panel(ui_alpha, st, 8.0 * s, 1.0, PANEL, 215, [82, 96, 118], 110, 0.0);
        let ratios = stat_ratios(ship, shown);
        let step = (st.h - 22.0 * s) / ratios.len() as f32;
        line(
            "COMPARED WITH VANGUARD",
            FontId::Bold,
            pt_px(9.0, s, 7.5),
            st.x + 10.0 * s,
            st.y + st.h - 11.0 * s,
            AlignX::Left,
            st.w - 20.0 * s,
            MUTED,
        );
        let label_w = 74.0 * s;
        let bar_w = st.w - label_w - 20.0 * s;
        for (i, (name, ratio)) in ratios.iter().enumerate() {
            let y = st.y + st.h - 22.0 * s - (i as f32 + 0.5) * step;
            line(
                name,
                FontId::Regular,
                pt_px(9.0, s, 7.5),
                st.x + 10.0 * s,
                y,
                AlignX::Left,
                label_w,
                TEXT,
            );
            let col = if *ratio > 1.001 {
                SUCCESS
            } else if *ratio < 0.999 {
                DANGER
            } else {
                ACCENT
            };
            let h = (step * 0.55).min(7.0 * s);
            let bar = UiRect::new(st.x + 10.0 * s + label_w, y - h * 0.5, bar_w, h);
            draw_bar(ui_alpha, bar, ratio / 1.6, col, 1.0);
            ui_alpha.rect(bar.x + bar.w / 1.6 - 1.0, y - h, 2.0, h * 2.0, linear_rgba(TEXT, 210, 1.0));
        }

        // Variant cards.
        for (i, (rect, v)) in l.variant_cards.iter().zip(&ship.variants).enumerate() {
            let open = owned && variant_is_unlocked(&self.progress, ship, i);
            let here = i == shown;
            let worn = ship.id == equipped.id && i == equipped_variant;
            let look = palette_for(v.look);
            let hover = self.has_pointer && rect.contains(self.hovered_pos[0], self.hovered_pos[1]);
            draw_panel(
                ui_alpha,
                *rect,
                8.0 * s,
                if here { 2.4 } else { 1.0 },
                mix_rgb(PANEL, look.accent, if here || hover { 0.16 } else { 0.06 }),
                230,
                if worn { SUCCESS } else if here { look.accent } else { [82, 96, 118] },
                if here || worn { 240 } else { 110 },
                if here { 4.0 * s } else { 0.0 },
            );
            // Colour chip of the variant's look.
            let chip = 9.0 * s;
            let top = rect.y + rect.h - 13.0 * s;
            for (n, c) in [look.body, look.accent, look.trail].into_iter().enumerate() {
                ui_alpha.panel(
                    rect.x + rect.w - 10.0 * s - (3 - n) as f32 * (chip + 2.0 * s),
                    top - chip * 0.5,
                    chip,
                    chip,
                    2.0 * s,
                    linear_rgba(c, if open { 255 } else { 110 }, 1.0),
                );
            }
            let x = rect.x + 9.0 * s;
            let max = rect.w - 16.0 * s;
            line(
                v.name,
                FontId::Head,
                pt_px(12.0, s, 9.5),
                x,
                top,
                AlignX::Left,
                max - 36.0 * s,
                if open { TEXT } else { MUTED },
            );
            let px = pt_px(11.5, s, 8.0);
            let lh = px * 1.25;
            let mut y = top - 21.0 * s;
            for (text, col) in [(v.up, SUCCESS), (v.down, DANGER)] {
                for part in fonts.wrap_lines(FontId::Regular, px, text, max).into_iter().take(2) {
                    line(&part, FontId::Regular, px, x, y, AlignX::Left, max, col);
                    y -= lh;
                }
                y -= 2.0 * s;
            }
            let (state, state_col) = if worn {
                ("EQUIPPED".to_string(), SUCCESS)
            } else if open {
                let how = match self.input_device {
                    InputDevice::KeyboardMouse => "CLICK TO EQUIP",
                    InputDevice::Gamepad => "A TO EQUIP",
                    InputDevice::Touch => "TAP TO EQUIP",
                };
                (how.to_string(), ACCENT)
            } else if owned {
                (format!("MASTERY {}", VARIANT_LEVEL[i]), GOLD)
            } else {
                ("SHIP LOCKED".to_string(), MUTED)
            };
            line(
                &state,
                FontId::Bold,
                pt_px(9.0, s, 7.5),
                x,
                rect.y + 9.0 * s,
                AlignX::Left,
                max,
                state_col,
            );
        }
    }

    fn draw_upgrades_tab(
        &self,
        l: &HangarLayout,
        ui_alpha: &mut SdfBatch,
        ui_add: &mut SdfBatch,
        ui_text: &mut TextBatch,
        fonts: &FontPack,
    ) {
        let s = l.s;
        let stardust = self.progress.stardust;
        for (b, head) in l.branch_heads.iter().enumerate() {
            ui_text.draw(
                BRANCH_NAMES[b],
                FontId::Head,
                pt_px(12.5, s, 10.0),
                head.x + head.w * 0.5,
                head.y + head.h * 0.5,
                AlignX::Center,
                AlignY::Center,
                ACCENT,
                250,
                true,
            );
        }
        // Balance and respec under the tree.
        let r = l.respec;
        ui_text.draw(
            format!("Stardust: {}", format_score_commas(stardust)),
            FontId::Head,
            pt_px(13.5, s, 10.5),
            l.area.x,
            r.y + r.h * 0.5,
            AlignX::Left,
            AlignY::Center,
            GOLD,
            255,
            true,
        );
        let focused = self.cursor >= META_COUNT;
        draw_panel(
            ui_alpha,
            r,
            r.h * 0.5,
            if focused { 2.4 } else { 1.2 },
            mix_rgb(PANEL, GOLD, if focused { 0.22 } else { 0.08 }),
            235,
            GOLD,
            if focused { 240 } else { 110 },
            if focused { 4.0 * s } else { 0.0 },
        );
        let label = if self.respec_armed { "Confirm respec" } else { "Respec (full refund)" };
        ui_text.draw(
            fonts.fit_text(FontId::Bold, pt_px(11.0, s, 9.0), label, r.w - 12.0 * s),
            FontId::Bold,
            pt_px(11.0, s, 9.0),
            r.x + r.w * 0.5,
            r.y + r.h * 0.5,
            AlignX::Center,
            AlignY::Center,
            TEXT,
            255,
            true,
        );

        // Failed purchases shake the cursor card; the offset decays to zero.
        let shake = if self.shake_left > 0.0 && !self.reduce_motion {
            (self.shake_left * 90.0).sin() * 6.0 * s * (self.shake_left / SHAKE_SECONDS)
        } else {
            0.0
        };
        for b in 0..3 {
            // The trunk each branch hangs from.
            let mut above = l.branch_heads[b].y;
            for i in branch_nodes(b) {
                let base = l.upgrade_nodes[i];
                let x = base.x + 20.0 * s;
                let lit = self.progress.meta.level(i) > 0;
                ui_alpha.rect(
                    x - 1.5 * s,
                    base.y + base.h - 1.0,
                    3.0 * s,
                    (above - base.y - base.h + 2.0).max(0.0),
                    linear_rgba(if lit { META_UPGRADES[i].accent } else { [70, 84, 104] }, 235, 1.0),
                );
                above = base.y;
            }
        }
        for (i, base) in l.upgrade_nodes.iter().enumerate() {
            let def = &META_UPGRADES[i];
            let level = self.progress.meta.level(i);
            let cost = self.progress.meta.next_cost(i);
            let affordable = cost.is_some_and(|c| stardust >= c);
            let ready = affordable || cost.is_none() || level > 0;
            let is_cursor = i == self.cursor;
            let hover = self.has_pointer && base.contains(self.hovered_pos[0], self.hovered_pos[1]);
            let rect = if is_cursor {
                UiRect::new(base.x + shake, base.y, base.w, base.h)
            } else {
                *base
            };
            draw_panel(
                ui_alpha,
                rect,
                7.0 * s,
                if is_cursor { 2.4 } else { 1.2 },
                mix_rgb(PANEL, def.accent, if is_cursor || hover { 0.20 } else if ready { 0.11 } else { 0.03 }),
                230,
                if ready || is_cursor { def.accent } else { [80, 92, 112] },
                if is_cursor { 240 } else { 140 },
                if is_cursor { 4.0 * s } else { 0.0 },
            );
            let icon_r = (rect.h * 0.24).min(12.0 * s);
            let icon_x = rect.x + 20.0 * s;
            let icon_col = if ready {
                def.accent
            } else {
                mix_rgb(def.accent, [120, 130, 145], 0.5)
            };
            draw_upgrade_icon(ui_alpha, ui_add, i, icon_x, rect.y + rect.h * 0.5, icon_r, icon_col);
            let x = rect.x + 40.0 * s;
            let right = rect.x + rect.w - 8.0 * s;
            let price_w = 52.0 * s;
            let name_pt = pt_px(11.5, s, 9.0);
            let desc_pt = pt_px(9.5, s, 7.5);
            ui_text.draw(
                fonts.fit_text(FontId::Head, name_pt, def.name, right - x - price_w),
                FontId::Head,
                name_pt,
                x,
                rect.y + rect.h * 0.69,
                AlignX::Left,
                AlignY::Center,
                if ready { TEXT } else { MUTED },
                255,
                false,
            );
            ui_text.draw(
                fonts.fit_text(FontId::Regular, desc_pt, def.desc, right - x - price_w),
                FontId::Regular,
                desc_pt,
                x,
                rect.y + rect.h * 0.29,
                AlignX::Left,
                AlignY::Center,
                MUTED,
                240,
                false,
            );
            let (price, price_col) = match cost {
                None => ("MAX".to_string(), SUCCESS),
                Some(c) => (format_score_commas(c), if affordable { GOLD } else { MUTED }),
            };
            ui_text.draw(
                price,
                FontId::Bold,
                pt_px(11.0, s, 9.0),
                right,
                rect.y + rect.h * 0.69,
                AlignX::Right,
                AlignY::Center,
                price_col,
                255,
                false,
            );
            // One pip per rank.
            let pip = 6.0 * s;
            let max = def.max_level as usize;
            for p in 0..max {
                let col = if p < level as usize {
                    linear_rgba(def.accent, 255, 1.0)
                } else {
                    linear_rgba([60, 72, 94], 220, 1.0)
                };
                let px = right - (max - p) as f32 * (pip + 2.0 * s);
                ui_alpha.rect(px, rect.y + rect.h * 0.29 - pip * 0.5, pip, pip, col);
            }
        }
    }

    fn draw_achievements_tab(
        &self,
        l: &HangarLayout,
        ui_alpha: &mut SdfBatch,
        ui_add: &mut SdfBatch,
        ui_text: &mut TextBatch,
        fonts: &FontPack,
    ) {
        let s = l.s;
        let pad = 16.0 * s;
        let order = ach_display_order();
        let totals = lifetime_totals(&self.progress);
        let best = best_known_run(&self.progress);
        let page = self.clamped_ach_page(l);
        let start = (page * l.ach_per_page).min(order.len());
        let end = (start + l.ach_per_page).min(order.len());

        let row_h = ROW_H * s;
        let gap = ROW_GAP * s;
        let chip_w = 92.0 * s;
        let chip_h = 20.0 * s;
        let right_w = 150.0 * s;
        let icon_r = 21.0 * s;
        let icon_x = l.area.x + 34.0 * s;
        let text_x = l.area.x + 64.0 * s;
        let text_w = (l.area.w - 64.0 * s - right_w - pad).max(120.0);
        // Right-hand column (chip, category, progress numbers) hangs off this edge.
        let right_edge = l.area.x + l.area.w - pad;

        for (i, &ach) in order[start..end].iter().enumerate() {
            let earned = self.progress.achievements.iter().any(|id| id == ach.id);
            let row_y = l.area.y + l.area.h - ((i + 1) as f32) * row_h - (i as f32) * gap;
            let r = UiRect::new(l.area.x, row_y, l.area.w, row_h);
            draw_panel(
                ui_alpha,
                r,
                7.0 * s,
                1.4,
                mix_rgb(
                    PANEL,
                    if earned { SUCCESS } else { MUTED },
                    if earned { 0.14 } else { 0.04 },
                ),
                215,
                if earned { SUCCESS } else { [82, 96, 118] },
                if earned { 180 } else { 90 },
                2.0 * s,
            );
            // Left status stripe
            ui_alpha.panel(
                r.x,
                r.y,
                (5.0 * s).max(3.0),
                r.h,
                2.0,
                linear_rgba(if earned { SUCCESS } else { MUTED }, 240, 1.0),
            );

            // Achievement medallion icon (3D monolith if hidden secret, otherwise unique semantic sigil)
            let (cat_icon, cat_col) = match ach.category {
                AchCategory::Combat => (IconId::AchCatCombat, [255, 116, 98]),
                AchCategory::Survival => (IconId::AchCatSurvival, [61, 224, 150]),
                AchCategory::Bosses => (IconId::AchCatBosses, [194, 132, 255]),
                AchCategory::Mastery => (IconId::AchCatMastery, GOLD),
                AchCategory::Career => (IconId::AchCatCareer, ACCENT),
            };
            let is_secret_locked = ach.secret && !earned;
            let ach_icon = if is_secret_locked {
                IconId::AchSecretLocked
            } else {
                IconId::from_achievement(ach.id)
            };
            let icon_tint = if is_secret_locked {
                MUTED
            } else if earned {
                cat_col
            } else {
                mix_rgb(cat_col, MUTED, 0.55)
            };
            draw_icon(
                ach_icon,
                icon_x,
                row_y + row_h * 0.5,
                icon_r,
                icon_tint,
                if earned || is_secret_locked {
                    1.0
                } else {
                    0.65
                },
                self.t + i as f32 * 0.4,
                self.t == 0.0,
                ui_alpha,
                ui_add,
            );

            let top = row_y + row_h - 10.0 * s;
            let name_px = pt_px(15.5, s, 11.0);
            let name_fit = fonts.fit_text(FontId::Bold, name_px, shown_name(ach, earned), text_w);
            ui_text.draw(
                name_fit,
                FontId::Bold,
                name_px,
                text_x,
                top,
                AlignX::Left,
                AlignY::Top,
                if earned { TEXT } else { MUTED },
                255,
                true,
            );
            let desc_px = pt_px(11.5, s, 9.5);
            let desc_fit = fonts.fit_text(
                FontId::Regular,
                desc_px,
                shown_description(ach, earned),
                text_w,
            );
            ui_text.draw(
                desc_fit,
                FontId::Regular,
                desc_px,
                text_x,
                top - 26.0 * s,
                AlignX::Left,
                AlignY::Top,
                MUTED,
                235,
                false,
            );

            let chip_r = UiRect::new(
                right_edge - chip_w,
                row_y + row_h - 10.0 * s - chip_h,
                chip_w,
                chip_h,
            );
            draw_chip(
                ui_alpha,
                ui_text,
                chip_r,
                if earned { "EARNED" } else { "LOCKED" },
                earned,
                false,
                if earned { SUCCESS } else { MUTED },
                pt_px(9.5, s, 8.0),
                s,
                1.0,
            );
            // 3D metallic category medallion next to category label
            let cat_y = row_y + row_h - 41.0 * s;
            draw_icon(
                cat_icon,
                right_edge - 62.0 * s,
                cat_y,
                7.5 * s,
                cat_col,
                0.95,
                self.t + i as f32 * 0.5,
                self.t == 0.0,
                ui_alpha,
                ui_add,
            );
            ui_text.draw(
                ach.category.label(),
                FontId::Regular,
                pt_px(9.5, s, 8.0),
                right_edge,
                cat_y,
                AlignX::Right,
                AlignY::Center,
                MUTED,
                220,
                false,
            );

            // Bottom line: progress bar with numbers, a plain goal, or nothing when earned/secret.
            let bottom_y = row_y + 16.0 * s;
            match ach_progress(ach, earned, &best, &totals) {
                AchProgress::Bar { current, target } => {
                    let shown = current.min(target);
                    let frac = (shown as f32 / target.max(1) as f32).clamp(0.0, 1.0);
                    let bar_h = 6.0 * s;
                    let bar_y = bottom_y - bar_h * 0.5;
                    ui_alpha.panel(
                        text_x,
                        bar_y,
                        text_w,
                        bar_h,
                        bar_h * 0.5,
                        linear_rgba([30, 44, 66], 230, 1.0),
                    );
                    if frac > 0.0 {
                        ui_alpha.panel(
                            text_x,
                            bar_y,
                            (text_w * frac).max(bar_h),
                            bar_h,
                            bar_h * 0.5,
                            linear_rgba(ACCENT, 235, 1.0),
                        );
                    }
                    ui_text.draw(
                        format!(
                            "{} / {}",
                            fmt_value(ach.cond, shown),
                            fmt_value(ach.cond, target)
                        ),
                        FontId::Regular,
                        pt_px(10.5, s, 8.5),
                        right_edge,
                        bottom_y,
                        AlignX::Right,
                        AlignY::Center,
                        TEXT,
                        235,
                        false,
                    );
                }
                AchProgress::Goal(target) => {
                    ui_text.draw(
                        format!("Goal {}", fmt_value(ach.cond, target)),
                        FontId::Regular,
                        pt_px(10.0, s, 8.0),
                        text_x,
                        bottom_y,
                        AlignX::Left,
                        AlignY::Center,
                        MUTED,
                        210,
                        false,
                    );
                }
                AchProgress::Nothing => {}
            }
        }

        let total = ACHIEVEMENTS.len();
        let earned_n = ACHIEVEMENTS
            .iter()
            .filter(|a| self.progress.achievements.iter().any(|id| id == a.id))
            .count();
        let pct = if total > 0 { earned_n * 100 / total } else { 0 };
        let info = format!(
            "Page {}/{}   |   {earned_n} / {total} earned ({pct}%)",
            page + 1,
            l.ach_page_count,
        );
        ui_text.draw(
            info,
            FontId::Regular,
            pt_px(12.5, s, 10.0),
            l.panel.x + l.panel.w * 0.5,
            l.panel.y + 24.0 * s,
            AlignX::Center,
            AlignY::Center,
            MUTED,
            245,
            true,
        );
    }
}

/// What the bottom line of an achievement row shows.
enum AchProgress {
    /// Numbers the player can see moving: lifetime totals, or the best known wave and score.
    Bar { current: i64, target: i64 },
    /// Run-only stat with no saved best. Only the target is shown.
    Goal(i64),
    /// Nothing to show: already earned, or a secret achievement.
    Nothing,
}

/// Achievements in display order: grouped by category, definition order within each group.
fn ach_display_order() -> Vec<&'static AchievementDef> {
    let mut order: Vec<&'static AchievementDef> = ACHIEVEMENTS.iter().collect();
    order.sort_by_key(|a| {
        AchCategory::ALL
            .iter()
            .position(|c| *c == a.category)
            .unwrap_or(usize::MAX)
    });
    order
}

/// Lifetime totals as the achievement engine reads them, from the saved progress.
fn lifetime_totals(p: &ProgressData) -> AchTotals {
    AchTotals {
        best_wave: p.best_wave,
        best_score: p.best_score,
        total_kills: p.total_kills,
        bosses_defeated: p.bosses_defeated,
        runs_played: p.runs_played,
        daily_runs: p.daily_runs,
        bosses_seen: p.bosses_seen.clone(),
        arenas_cleared: p.arenas_cleared.clone(),
    }
}

/// Stand-in run for progress bars. Only the lifetime best wave and score are saved per run,
/// so they are the only per-run values shown as progress.
fn best_known_run(p: &ProgressData) -> RunStats {
    let mut run = RunStats::new();
    run.wave = p.best_wave;
    run.score = p.best_score;
    run
}

fn ach_progress(
    ach: &AchievementDef,
    earned: bool,
    best: &RunStats,
    totals: &AchTotals,
) -> AchProgress {
    if earned || ach.secret {
        return AchProgress::Nothing;
    }
    let (current, target) = progress_of(ach, best, totals);
    match ach.cond {
        AchCondition::TotalAtLeast(..) => AchProgress::Bar { current, target },
        AchCondition::RunAtLeast("wave", _) | AchCondition::RunAtLeast("score", _) => {
            AchProgress::Bar { current, target }
        }
        _ => AchProgress::Goal(target),
    }
}

/// Format a condition value for display. Float conditions are stored in thousandths.
fn fmt_value(cond: AchCondition, v: i64) -> String {
    match cond {
        AchCondition::RunFloatAtLeast("survived_s", _) => {
            let secs = (v / 1000).max(0);
            format!("{}:{:02}", secs / 60, secs % 60)
        }
        AchCondition::RunFloatAtLeast(_, _) => format!("{:.1}x", v as f32 / 1000.0),
        _ => group_digits(v),
    }
}

fn group_digits(v: i64) -> String {
    let digits = v.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if v < 0 {
        out.push('-');
    }
    let len = digits.len();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Upgrade glyphs drawn from SDF primitives, in `META_UPGRADES` order.
fn draw_upgrade_icon(
    sdf: &mut SdfBatch,
    glow: &mut SdfBatch,
    idx: usize,
    x: f32,
    y: f32,
    r: f32,
    rgb: [u8; 3],
) {
    let c = linear_rgba(rgb, 255, 1.0);
    glow.glow(x, y, r * 1.6, 2.0, linear_rgba(rgb, 70, 1.0));
    match idx {
        // Hull plating: ring with a cross
        0 => {
            sdf.ring(x, y, r, r, r * 0.22, c);
            sdf.line(x - r * 0.5, y, x + r * 0.5, y, r * 0.2, c);
            sdf.line(x, y - r * 0.5, x, y + r * 0.5, r * 0.2, c);
        }
        // Ordnance: shell pointing right
        1 => sdf.triangle(
            [x - r * 0.6, y - r * 0.7],
            [x - r * 0.6, y + r * 0.7],
            [x + r * 0.9, y],
            c,
        ),
        // Thrusters: exhaust flame pointing down
        2 => sdf.triangle(
            [x - r * 0.55, y + r * 0.5],
            [x + r * 0.55, y + r * 0.5],
            [x, y - r * 0.9],
            c,
        ),
        // Capacitor: cell with a terminal
        3 => {
            sdf.rect(x - r * 0.6, y - r * 0.4, r * 1.2, r * 0.8, c);
            sdf.rect(x - r * 0.2, y + r * 0.4, r * 0.4, r * 0.25, c);
        }
        // Salvage: scanner ring with a sweep
        4 => {
            sdf.ring(x, y, r, r, r * 0.2, c);
            sdf.line(x, y, x + r * 0.7, y + r * 0.7, r * 0.2, c);
        }
        // Mutation splicer: two interlocking rings
        5 => {
            sdf.ring(x - r * 0.25, y, r * 0.7, r * 0.7, r * 0.18, c);
            sdf.ring(x + r * 0.25, y, r * 0.7, r * 0.7, r * 0.18, c);
        }
        // Launch barrier: tall shield outline
        6 => sdf.ring(x, y, r * 0.7, r, r * 0.2, c),
        // Focus lens: ring around a dot
        7 => {
            sdf.ring(x, y, r, r, r * 0.2, c);
            sdf.circle(x, y, r * 0.38, c);
        }
        // Second wind: a rising chevron over a bar
        8 => {
            sdf.line(x - r * 0.6, y - r * 0.1, x, y + r * 0.7, r * 0.22, c);
            sdf.line(x, y + r * 0.7, x + r * 0.6, y - r * 0.1, r * 0.22, c);
            sdf.rect(x - r * 0.6, y - r * 0.7, r * 1.2, r * 0.25, c);
        }
        // Armoury: crate
        9 => {
            sdf.rect(x - r * 0.7, y - r * 0.6, r * 1.4, r * 0.9, c);
            sdf.rect(x - r * 0.8, y + r * 0.4, r * 1.6, r * 0.25, c);
        }
        // Luck: four-leaf diamond
        10 => {
            sdf.triangle([x - r * 0.8, y], [x, y + r * 0.8], [x + r * 0.8, y], c);
            sdf.triangle([x - r * 0.8, y], [x, y - r * 0.8], [x + r * 0.8, y], c);
        }
        // Broker: stacked coins
        11 => {
            for n in 0..3 {
                sdf.rect(x - r * 0.65, y - r * 0.7 + n as f32 * r * 0.5, r * 1.3, r * 0.3, c);
            }
        }
        // Restock: two opposed arrows
        12 => {
            sdf.triangle([x - r * 0.8, y + r * 0.35], [x, y + r * 0.8], [x, y - r * 0.1], c);
            sdf.triangle([x + r * 0.8, y - r * 0.35], [x, y - r * 0.8], [x, y + r * 0.1], c);
        }
        // Star charts: four-point star
        _ => {
            sdf.triangle([x - r * 0.3, y], [x, y + r], [x + r * 0.3, y], c);
            sdf.triangle([x - r * 0.3, y], [x, y - r], [x + r * 0.3, y], c);
            sdf.triangle([x, y - r * 0.3], [x - r, y], [x, y + r * 0.3], c);
            sdf.triangle([x, y - r * 0.3], [x + r, y], [x, y + r * 0.3], c);
        }
    }
}
