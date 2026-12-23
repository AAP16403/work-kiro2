use std::path::Path;

use crate::render::icons::{draw_icon, IconId};
use crate::render::player_art::draw_character_preview;
use crate::render::sdf::{linear_rgba, mix_rgb, SdfBatch};
use crate::render::text::{AlignX, AlignY, FontId, FontPack, TextBatch};
use crate::save::progress::{load_progress, save_progress, skin_is_unlocked, ProgressData};
use crate::sim::achievements::{
    progress_of, shown_description, shown_name, AchCategory, AchCondition, AchTotals,
    AchievementDef, RunStats, ACHIEVEMENTS,
};
use crate::sim::archetypes::{
    get_archetype, normalize_archetype_id, ARCHETYPES, DEFAULT_ARCHETYPE_ID,
};
use crate::sim::meta::{META_COUNT, META_UPGRADES};
use crate::ui::hud::format_score_commas;
use crate::sim::skins::{get_skin, unlock_hint, Palette, UnlockRule, DEFAULT_SKIN_ID, SKINS};
use crate::ui::theme::{
    draw_button, draw_chip, draw_panel, pt_px, ui_scale, ui_scale_cap, ButtonStyle, UiRect, ACCENT,
    BACKGROUND, DANGER, GOLD, MUTED, PANEL, SUCCESS, TEXT,
};

const MESSAGE_SECONDS: f32 = 3.0;
const MIN_CARD_W: f32 = 240.0;
const CARD_MAX_H: f32 = 160.0;
const CARD_GAP: f32 = 14.0;
const ROW_H: f32 = 82.0;
const ROW_GAP: f32 = 10.0;
const UPGRADE_MIN_CARD_W: f32 = 196.0;
const UPGRADE_CARD_MAX_H: f32 = 150.0;
const UPGRADE_NOTE_H: f32 = 26.0;
/// Band above the upgrade cards that holds the Stardust balance.
const UPGRADE_BALANCE_H: f32 = 24.0;
const SHAKE_SECONDS: f32 = 0.3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HangarTab {
    Ships,
    Upgrades,
    Skins,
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
    SkinEquipped(String),
    ArchetypeEquipped(String),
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

struct HangarLayout {
    s: f32,
    panel: UiRect,
    area: UiRect,
    btn_ships: UiRect,
    btn_skins: UiRect,
    btn_ach: UiRect,
    btn_back: UiRect,
    btn_prev: UiRect,
    btn_next: UiRect,
    btn_upgrades: UiRect,
    cols: usize,
    cards: Vec<(UiRect, &'static str)>,
    ship_cols: usize,
    ship_cards: Vec<(UiRect, &'static str)>,
    upgrade_cols: usize,
    upgrade_cards: Vec<UiRect>,
    upgrade_note_y: f32,
    ach_per_page: usize,
    ach_page_count: usize,
}

pub struct HangarScreen {
    pub tab: HangarTab,
    pub cursor: usize,
    pub ach_page: usize,
    pub progress: ProgressData,
    t: f32,
    message: String,
    message_color: [u8; 3],
    message_left: f32,
    /// Seconds left of the failed-purchase shake on the cursor card.
    shake_left: f32,
    reduce_motion: bool,

    btn_ships: ButtonStyle,
    btn_upgrades: ButtonStyle,
    btn_skins: ButtonStyle,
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

impl HangarScreen {
    pub fn new() -> Self {
        Self {
            tab: HangarTab::Ships,
            cursor: 0,
            ach_page: 0,
            progress: ProgressData::default(),
            t: 0.0,
            message: String::new(),
            message_color: MUTED,
            message_left: 0.0,
            shake_left: 0.0,
            reduce_motion: false,
            btn_ships: ButtonStyle::new("Ships", PANEL, ACCENT),
            btn_upgrades: ButtonStyle::new("Upgrades", PANEL, ACCENT),
            btn_skins: ButtonStyle::new("Skins", PANEL, ACCENT),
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
        self.sync_cursor_for_tab();
    }

    fn sync_cursor_for_tab(&mut self) {
        match self.tab {
            HangarTab::Ships => {
                let sel = self.selected_archetype_id().to_string();
                self.cursor = ARCHETYPES.iter().position(|a| a.id == sel).unwrap_or(0);
            }
            HangarTab::Upgrades => self.cursor = 0,
            HangarTab::Skins => {
                let sel = self.selected_id().to_string();
                self.cursor = SKINS.iter().position(|s| s.id == sel).unwrap_or(0);
            }
            HangarTab::Achievements => {}
        }
    }

    pub fn selected_archetype_id(&self) -> &str {
        if self.progress.selected_archetype.is_empty() {
            DEFAULT_ARCHETYPE_ID
        } else {
            &self.progress.selected_archetype
        }
    }

    pub fn choose_archetype(
        &mut self,
        arch_id: &str,
        progress_path: Option<&Path>,
    ) -> HangarAction {
        let norm = normalize_archetype_id(arch_id);
        let arch = get_archetype(&norm);
        self.progress.selected_archetype = norm.clone();
        if let Some(p) = progress_path {
            save_progress(p, &self.progress);
        }
        self.flash(format!("{} ship selected", arch.name), SUCCESS);
        HangarAction::ArchetypeEquipped(norm)
    }

    pub fn selected_id(&self) -> &str {
        if self.progress.selected_skin.is_empty() {
            DEFAULT_SKIN_ID
        } else {
            &self.progress.selected_skin
        }
    }

    pub fn set_tab(&mut self, tab: HangarTab) {
        if self.tab != tab {
            self.tab = tab;
            self.sync_cursor_for_tab();
        }
    }

    fn flash(&mut self, msg: impl Into<String>, color: [u8; 3]) {
        self.message = msg.into();
        self.message_color = color;
        self.message_left = MESSAGE_SECONDS;
    }

    pub fn choose(&mut self, skin_id: &str, progress_path: Option<&Path>) -> HangarAction {
        let Some(skin) = get_skin(skin_id) else {
            return HangarAction::None;
        };
        if !skin_is_unlocked(&self.progress, skin_id) {
            self.flash(
                format!("{} is locked. {}", skin.name, unlock_hint(skin)),
                DANGER,
            );
            return HangarAction::LockedRefused;
        }
        self.progress.selected_skin = skin.id.to_string();
        if let Some(p) = progress_path {
            save_progress(p, &self.progress);
        }
        self.flash(format!("{} selected", skin.name), SUCCESS);
        HangarAction::SkinEquipped(skin.id.to_string())
    }

    /// Buys the next level of permanent upgrade `idx`. The file is reloaded first so Stardust
    /// earned or spent elsewhere since the screen opened is never overwritten.
    fn buy_upgrade(&mut self, idx: usize, progress_path: Option<&Path>) -> HangarAction {
        let Some(def) = META_UPGRADES.get(idx) else {
            return HangarAction::None;
        };
        let mut data = match progress_path {
            Some(p) if p.is_file() => load_progress(p),
            _ => self.progress.clone(),
        };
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
        // Reuses the equip cue; the payload is not read by the caller.
        HangarAction::SkinEquipped(def.key.to_string())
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
            }
        }
        let layout = self.compute_layout(view_w, view_h);
        // A resize can shrink the page count; keep the stored page inside it so Prev/Next
        // step from the page the player actually sees.
        self.ach_page = self.clamped_ach_page(&layout);
        let [mx, my] = self.hovered_pos;
        let on_ships = self.tab == HangarTab::Ships;
        let on_upgrades = self.tab == HangarTab::Upgrades;
        let on_skins = self.tab == HangarTab::Skins;
        let on_ach = self.tab == HangarTab::Achievements;
        self.btn_ships.selected = on_ships;
        self.btn_upgrades.selected = on_upgrades;
        self.btn_skins.selected = on_skins;
        self.btn_ach.selected = on_ach;
        self.btn_ships.update_hover(
            self.has_pointer && layout.btn_ships.contains(mx, my),
            dt,
            reduce_motion,
        );
        self.btn_upgrades.update_hover(
            self.has_pointer && layout.btn_upgrades.contains(mx, my),
            dt,
            reduce_motion,
        );
        self.btn_skins.update_hover(
            self.has_pointer && layout.btn_skins.contains(mx, my),
            dt,
            reduce_motion,
        );
        self.btn_ach.update_hover(
            self.has_pointer && layout.btn_ach.contains(mx, my),
            dt,
            reduce_motion,
        );
        self.btn_back.update_hover(
            self.has_pointer && layout.btn_back.contains(mx, my),
            dt,
            reduce_motion,
        );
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
        if layout.btn_ships.contains(x, y) {
            self.set_tab(HangarTab::Ships);
            return HangarAction::None;
        }
        if layout.btn_upgrades.contains(x, y) {
            self.set_tab(HangarTab::Upgrades);
            return HangarAction::None;
        }
        if layout.btn_skins.contains(x, y) {
            self.set_tab(HangarTab::Skins);
            return HangarAction::None;
        }
        if layout.btn_ach.contains(x, y) {
            self.set_tab(HangarTab::Achievements);
            return HangarAction::None;
        }
        if self.tab == HangarTab::Ships {
            for (i, (rect, aid)) in layout.ship_cards.iter().enumerate() {
                if rect.contains(x, y) {
                    self.cursor = i;
                    return self.choose_archetype(aid, progress_path);
                }
            }
        } else if self.tab == HangarTab::Upgrades {
            for (i, rect) in layout.upgrade_cards.iter().enumerate() {
                if rect.contains(x, y) {
                    self.cursor = i;
                    return self.buy_upgrade(i, progress_path);
                }
            }
        } else if self.tab == HangarTab::Skins {
            for (i, (rect, sid)) in layout.cards.iter().enumerate() {
                if rect.contains(x, y) {
                    let moved = i != self.cursor;
                    self.cursor = i;
                    let act = self.choose(sid, progress_path);
                    if act == HangarAction::None && moved {
                        return HangarAction::Moved;
                    }
                    return act;
                }
            }
        } else {
            if layout.btn_prev.contains(x, y) {
                let page = self.clamped_ach_page(&layout);
                self.ach_page = page_step(page, -1, layout.ach_page_count);
                return HangarAction::Moved;
            }
            if layout.btn_next.contains(x, y) {
                let page = self.clamped_ach_page(&layout);
                self.ach_page = page_step(page, 1, layout.ach_page_count);
                return HangarAction::Moved;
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
                HangarTab::Upgrades => HangarTab::Skins,
                HangarTab::Skins => HangarTab::Achievements,
                HangarTab::Achievements => HangarTab::Ships,
            });
            return HangarAction::Moved;
        }
        let layout = self.compute_layout(view_w, view_h);
        if self.tab == HangarTab::Ships {
            if let Some(d) = dir {
                let before = self.cursor;
                self.cursor = grid_step(self.cursor, d, ARCHETYPES.len(), layout.ship_cols);
                return if self.cursor != before {
                    HangarAction::Moved
                } else {
                    HangarAction::None
                };
            }
            if activate && !ARCHETYPES.is_empty() {
                let aid = ARCHETYPES[self.cursor.min(ARCHETYPES.len() - 1)].id;
                return self.choose_archetype(aid, progress_path);
            }
        } else if self.tab == HangarTab::Upgrades {
            if let Some(d) = dir {
                let before = self.cursor;
                self.cursor = grid_step(self.cursor, d, META_COUNT, layout.upgrade_cols);
                return if self.cursor != before {
                    HangarAction::Moved
                } else {
                    HangarAction::None
                };
            }
            if activate {
                return self.buy_upgrade(self.cursor.min(META_COUNT - 1), progress_path);
            }
        } else if self.tab == HangarTab::Skins {
            if let Some(d) = dir {
                let before = self.cursor;
                self.cursor = grid_step(self.cursor, d, SKINS.len(), layout.cols);
                return if self.cursor != before {
                    HangarAction::Moved
                } else {
                    HangarAction::None
                };
            }
            if activate && !SKINS.is_empty() {
                let sid = SKINS[self.cursor.min(SKINS.len() - 1)].id;
                return self.choose(sid, progress_path);
            }
        } else if let Some(d) = dir {
            let step = match d {
                NavDir::Left | NavDir::Up => -1,
                NavDir::Right | NavDir::Down => 1,
            };
            let page = self.clamped_ach_page(&layout);
            self.ach_page = page_step(page, step, layout.ach_page_count);
            return HangarAction::Moved;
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
        let avail_tabs = (panel_w - pad * 2.0 - back_w - gap * 4.0).max(260.0 * s);
        let ships_w = (120.0 * s).min(avail_tabs * 0.22);
        let upgrades_w = (146.0 * s).min(avail_tabs * 0.26);
        let skins_w = (120.0 * s).min(avail_tabs * 0.22);
        let ach_w = (176.0 * s).min(avail_tabs - ships_w - upgrades_w - skins_w);
        let btn_ships = UiRect::new(panel_x + pad, top_row_y, ships_w, btn_h);
        let btn_upgrades = UiRect::new(btn_ships.x + btn_ships.w + gap, top_row_y, upgrades_w, btn_h);
        let btn_skins = UiRect::new(btn_upgrades.x + btn_upgrades.w + gap, top_row_y, skins_w, btn_h);
        let btn_ach = UiRect::new(btn_skins.x + btn_skins.w + gap, top_row_y, ach_w, btn_h);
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

        // Compute skin grid
        let n = SKINS.len();
        let cgap = CARD_GAP * s;
        let min_w = MIN_CARD_W * s;
        let cols = (((area_w + cgap) / (min_w + cgap)).floor() as usize).clamp(1, n.max(1));
        let rows = (n + cols - 1) / cols;
        let card_w = (area_w - cgap * ((cols.saturating_sub(1)) as f32)) / cols as f32;
        let card_h = (CARD_MAX_H * s)
            .min((area_h - cgap * ((rows.saturating_sub(1)) as f32)) / rows.max(1) as f32)
            .max(70.0);
        let grid_h = card_h * (rows as f32) + cgap * (rows.saturating_sub(1) as f32);
        let grid_top = area_y + area_h - ((area_h - grid_h).max(0.0)) * 0.5;

        let mut cards = Vec::with_capacity(n);
        for (i, skin) in SKINS.iter().enumerate() {
            let r = i / cols;
            let c = i % cols;
            let x = area_x + (c as f32) * (card_w + cgap);
            let y = grid_top - ((r + 1) as f32) * card_h - (r as f32) * cgap;
            cards.push((UiRect::new(x, y, card_w, card_h), skin.id));
        }

        // Compute ship archetype grid
        let sn = ARCHETYPES.len();
        let ship_cols = (((area_w + cgap) / (min_w + cgap)).floor() as usize).clamp(1, sn.max(1));
        let srows = (sn + ship_cols - 1) / ship_cols;
        let scard_w = (area_w - cgap * ((ship_cols.saturating_sub(1)) as f32)) / ship_cols as f32;
        let scard_h = (192.0 * s)
            .min((area_h - cgap * ((srows.saturating_sub(1)) as f32)) / srows.max(1) as f32)
            .max(82.0);
        let sgrid_h = scard_h * (srows as f32) + cgap * (srows.saturating_sub(1) as f32);
        let sgrid_top = area_y + area_h - ((area_h - sgrid_h).max(0.0)) * 0.5;
        let mut ship_cards = Vec::with_capacity(sn);
        for (i, arch) in ARCHETYPES.iter().enumerate() {
            let r = i / ship_cols;
            let c = i % ship_cols;
            let x = area_x + (c as f32) * (scard_w + cgap);
            let y = sgrid_top - ((r + 1) as f32) * scard_h - (r as f32) * cgap;
            ship_cards.push((UiRect::new(x, y, scard_w, scard_h), arch.id));
        }

        // Upgrades grid: top-aligned, with a note row kept free at the bottom.
        let upgrade_note_y = area_y + 6.0 * s;
        let up_grid_h = (area_h - (UPGRADE_NOTE_H + UPGRADE_BALANCE_H) * s).max(120.0);
        let up_min_w = UPGRADE_MIN_CARD_W * s;
        let upgrade_cols = if area_w >= 4.0 * up_min_w + 3.0 * cgap {
            4
        } else {
            2
        };
        let up_rows = (META_COUNT + upgrade_cols - 1) / upgrade_cols;
        let up_card_w = (area_w - cgap * (upgrade_cols - 1) as f32) / upgrade_cols as f32;
        let up_card_h = ((up_grid_h - cgap * (up_rows - 1) as f32) / up_rows as f32)
            .min(UPGRADE_CARD_MAX_H * s)
            .max(70.0);
        let up_top = area_y + area_h - UPGRADE_BALANCE_H * s;
        let mut upgrade_cards = Vec::with_capacity(META_COUNT);
        for i in 0..META_COUNT {
            let r = i / upgrade_cols;
            let c = i % upgrade_cols;
            let x = area_x + c as f32 * (up_card_w + cgap);
            let y = up_top - (r + 1) as f32 * up_card_h - r as f32 * cgap;
            upgrade_cards.push(UiRect::new(x, y, up_card_w, up_card_h));
        }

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
            btn_skins,
            btn_ach,
            btn_back,
            btn_prev,
            btn_next,
            cols,
            cards,
            ship_cols,
            ship_cards,
            upgrade_cols,
            upgrade_cards,
            upgrade_note_y,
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
            HangarTab::Ships => "Choose a starter ship archetype with unique combat perks.",
            HangarTab::Upgrades => "Spend Stardust on permanent upgrades that carry into every run.",
            HangarTab::Skins => "Pick a paint for your ship. Locked skins show how to earn them.",
            HangarTab::Achievements => "Every achievement, and earned status across all runs.",
        };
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
        draw_button(ui_alpha, ui_text, l.btn_skins, &tab_look(&self.btn_skins), tab_px, s);
        draw_button(ui_alpha, ui_text, l.btn_ach, &tab_look(&self.btn_ach), tab_px, s);
        draw_button(ui_alpha, ui_text, l.btn_back, &self.btn_back, tab_px, s);

        if self.tab == HangarTab::Ships {
            self.draw_ships_tab(&l, ui_alpha, ui_add, ui_text, fonts);
        } else if self.tab == HangarTab::Upgrades {
            self.draw_upgrades_tab(&l, ui_alpha, ui_add, ui_text, fonts);
        } else if self.tab == HangarTab::Skins {
            self.draw_skins_tab(&l, ui_alpha, ui_add, ui_text, fonts);
        } else {
            self.draw_achievements_tab(&l, ui_alpha, ui_add, ui_text, fonts);
            let pg_px = pt_px(13.5, s, 10.0);
            draw_button(ui_alpha, ui_text, l.btn_prev, &self.btn_prev, pg_px, s);
            draw_button(ui_alpha, ui_text, l.btn_next, &self.btn_next, pg_px, s);
        }

        // Footer bar / status flash
        let (footer_txt, footer_col) = if self.message_left > 0.0 && !self.message.is_empty() {
            (self.message.as_str(), self.message_color)
        } else if self.tab == HangarTab::Ships {
            (
                "ARROWS move  |  ENTER equip  |  TAB upgrades  |  ESC back",
                MUTED,
            )
        } else if self.tab == HangarTab::Upgrades {
            (
                "ARROWS move  |  ENTER buy  |  TAB skins  |  ESC back",
                MUTED,
            )
        } else if self.tab == HangarTab::Skins {
            (
                "ARROWS move  |  ENTER select  |  TAB achievements  |  ESC back",
                MUTED,
            )
        } else {
            ("ARROWS page  |  TAB ships  |  ESC back", MUTED)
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
        let selected_id = self.selected_archetype_id();
        for (idx, (rect, aid)) in l.ship_cards.iter().enumerate() {
            let arch = get_archetype(aid);
            let is_selected = arch.id == selected_id;
            let is_cursor = idx == self.cursor;
            let is_hovered =
                self.has_pointer && rect.contains(self.hovered_pos[0], self.hovered_pos[1]);
            if is_cursor {
                let pad = 3.0 * s;
                ui_alpha.panel_outline(
                    rect.x - pad,
                    rect.y - pad,
                    rect.w + 2.0 * pad,
                    rect.h + 2.0 * pad,
                    10.0 * s,
                    2.6,
                    linear_rgba(arch.accent, 240, 1.0),
                );
            }
            let bg = if is_selected {
                mix_rgb(PANEL, arch.accent, 0.22)
            } else if is_hovered {
                mix_rgb(PANEL, arch.accent, 0.12)
            } else {
                mix_rgb(PANEL, [24, 38, 60], 0.35)
            };
            draw_panel(
                ui_alpha,
                *rect,
                8.0 * s,
                if is_selected { 2.0 } else { 1.4 },
                bg,
                225,
                if is_selected {
                    arch.accent
                } else {
                    [90, 108, 138]
                },
                if is_selected { 235 } else { 120 },
                3.0 * s,
            );
            let pad = 12.0 * s;
            let top = rect.y + rect.h - pad;
            let inner_w = (rect.w - 2.0 * pad).max(40.0);
            // A pod emblem sits in the top-right corner of taller cards; text keeps clear of it.
            let emblem_w = if rect.h >= 120.0 * s { 66.0 * s } else { 0.0 };
            let text_w = (inner_w - emblem_w).max(40.0);
            ui_text.draw(
                arch.role,
                FontId::Bold,
                pt_px(9.5, s, 8.0),
                rect.x + pad,
                top - 6.0 * s,
                AlignX::Left,
                AlignY::Center,
                arch.accent,
                245,
                false,
            );
            let title_pt = pt_px(17.0, s, 12.5);
            ui_text.draw(
                fonts.fit_text(FontId::Head, title_pt, arch.name, text_w),
                FontId::Head,
                title_pt,
                rect.x + pad,
                top - 26.0 * s,
                AlignX::Left,
                AlignY::Center,
                TEXT,
                255,
                false,
            );
            if emblem_w > 0.0 {
                let palette = Palette {
                    body: mix_rgb(arch.accent, [255, 255, 255], 0.3),
                    accent: arch.accent,
                    eye: [250, 252, 255],
                    glow: arch.accent,
                    trail: arch.accent,
                    bullet: arch.accent,
                    cheek: mix_rgb(arch.accent, [255, 255, 255], 0.5),
                };
                let ex = rect.x + rect.w - pad - emblem_w * 0.5;
                let ey = top - emblem_w * 0.5 + 4.0 * s;
                ui_add.glow(ex, ey, 30.0 * s, 1.8, linear_rgba(arch.accent, 80, 1.1));
                draw_character_preview(ui_alpha, ui_add, ex, ey, 0.95 * s, self.t, is_selected, false, &palette);
            }
            // Perk lines wrap (at most two) above the equip badge instead of being cut off.
            let perk_pt = pt_px(10.5, s, 8.5);
            let perk_lh = 14.0 * s;
            let mut perk_lines =
                fonts.wrap_lines(FontId::Bold, perk_pt, arch.perk_line, inner_w);
            if perk_lines.len() > 2 {
                let rest = perk_lines.split_off(1).join(" ");
                perk_lines.push(fonts.fit_text(FontId::Bold, perk_pt, &rest, inner_w));
            }
            let perk_count = perk_lines.len().max(1);
            let perk_base = rect.y + 34.0 * s;
            // Description keeps clear of the perk block; lines wrap, not "...".
            let desc_pt = pt_px(11.0, s, 9.0);
            let line_h = 13.0 * s;
            let first_y = top - 50.0 * s;
            let perk_top = perk_base + perk_lh * (perk_count - 1) as f32 + 12.0 * s;
            let max_lines = (((first_y - perk_top) / line_h).floor() as usize + 1).clamp(1, 3);
            let mut lines = fonts.wrap_lines(FontId::Regular, desc_pt, arch.desc, text_w);
            if lines.len() > max_lines {
                let rest = lines.split_off(max_lines - 1).join(" ");
                lines.push(fonts.fit_text(FontId::Regular, desc_pt, &rest, text_w));
            }
            for (n, line) in lines.into_iter().enumerate() {
                ui_text.draw(
                    line,
                    FontId::Regular,
                    desc_pt,
                    rect.x + pad,
                    first_y - n as f32 * line_h,
                    AlignX::Left,
                    AlignY::Center,
                    MUTED,
                    235,
                    false,
                );
            }
            for (n, line) in perk_lines.into_iter().enumerate() {
                let from_bottom = (perk_count - 1 - n) as f32;
                ui_text.draw(
                    line,
                    FontId::Bold,
                    perk_pt,
                    rect.x + pad,
                    perk_base + from_bottom * perk_lh,
                    AlignX::Left,
                    AlignY::Center,
                    mix_rgb(arch.accent, TEXT, 0.35),
                    245,
                    false,
                );
            }
            let badge = if is_selected {
                "EQUIPPED"
            } else {
                "TAP / ENTER TO EQUIP"
            };
            ui_text.draw(
                badge,
                FontId::Bold,
                pt_px(9.5, s, 8.0),
                rect.x + pad,
                rect.y + 14.0 * s,
                AlignX::Left,
                AlignY::Center,
                if is_selected { SUCCESS } else { MUTED },
                240,
                false,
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
        let area = l.area;
        let stardust = self.progress.stardust;
        ui_text.draw(
            format!("STARDUST  {}", format_score_commas(stardust)),
            FontId::Head,
            pt_px(14.0, s, 10.5),
            area.x + area.w,
            area.y + area.h - UPGRADE_BALANCE_H * s * 0.5,
            AlignX::Right,
            AlignY::Center,
            GOLD,
            255,
            true,
        );
        ui_text.draw(
            "Daily Challenge ignores upgrades.",
            FontId::Regular,
            pt_px(11.0, s, 9.0),
            area.x,
            l.upgrade_note_y,
            AlignX::Left,
            AlignY::Center,
            MUTED,
            235,
            true,
        );

        // Failed purchases shake the cursor card; the offset decays to zero.
        let shake = if self.shake_left > 0.0 && !self.reduce_motion {
            (self.shake_left * 90.0).sin() * 6.0 * s * (self.shake_left / SHAKE_SECONDS)
        } else {
            0.0
        };
        let pad = 14.0 * s;
        for (i, base) in l.upgrade_cards.iter().enumerate() {
            let Some(def) = META_UPGRADES.get(i) else {
                continue;
            };
            let level = self.progress.meta.level(i);
            let cost = self.progress.meta.next_cost(i);
            let maxed = cost.is_none();
            let affordable = cost.is_some_and(|c| stardust >= c);
            let is_cursor = i == self.cursor;
            let is_hovered =
                self.has_pointer && base.contains(self.hovered_pos[0], self.hovered_pos[1]);
            let rect = if is_cursor {
                UiRect::new(base.x + shake, base.y, base.w, base.h)
            } else {
                *base
            };
            let ready = affordable || maxed;

            if is_cursor {
                let outline = 3.0 * s;
                ui_alpha.panel_outline(
                    rect.x - outline,
                    rect.y - outline,
                    rect.w + 2.0 * outline,
                    rect.h + 2.0 * outline,
                    10.0 * s,
                    2.6,
                    linear_rgba(def.accent, 240, 1.0),
                );
            }
            let fill = if ready {
                mix_rgb(PANEL, def.accent, if is_hovered { 0.20 } else { 0.14 })
            } else {
                mix_rgb(PANEL, [24, 38, 60], 0.35)
            };
            draw_panel(
                ui_alpha,
                rect,
                8.0 * s,
                if affordable { 2.0 } else { 1.4 },
                fill,
                225,
                if ready { def.accent } else { [80, 92, 112] },
                if affordable { 235 } else { 120 },
                3.0 * s,
            );

            // Medallion icon, name beside it, effect text beneath.
            let top = rect.y + rect.h - pad;
            let medal_r = 19.0 * s;
            let medal_x = rect.x + pad + medal_r;
            let medal_y = top - medal_r;
            let medal_fill = if ready { mix_rgb(PANEL, def.accent, 0.30) } else { [20, 30, 46] };
            ui_alpha.circle(medal_x, medal_y, medal_r, linear_rgba(medal_fill, 255, 1.0));
            ui_alpha.ring(
                medal_x,
                medal_y,
                medal_r,
                medal_r,
                1.6 * s,
                linear_rgba(if ready { def.accent } else { [80, 92, 112] }, 230, 1.0),
            );
            let icon_col = if ready {
                def.accent
            } else {
                mix_rgb(def.accent, [120, 130, 145], 0.5)
            };
            draw_upgrade_icon(ui_alpha, ui_add, i, medal_x, medal_y, 13.0 * s, icon_col);

            let name_x = rect.x + pad + medal_r * 2.0 + 8.0 * s;
            let name_w = (rect.x + rect.w - pad - name_x).max(40.0);
            let name_pt = pt_px(13.0, s, 10.0);
            ui_text.draw(
                fonts.fit_text(FontId::Head, name_pt, def.name, name_w),
                FontId::Head,
                name_pt,
                name_x,
                medal_y,
                AlignX::Left,
                AlignY::Center,
                if ready { TEXT } else { MUTED },
                255,
                false,
            );

            // Effect, wrapped to at most two lines.
            let desc_pt = pt_px(10.5, s, 8.5);
            let desc_w = (rect.w - 2.0 * pad).max(40.0);
            let mut lines = fonts.wrap_lines(FontId::Regular, desc_pt, def.desc, desc_w);
            if lines.len() > 2 {
                let rest = lines.split_off(1).join(" ");
                lines.push(fonts.fit_text(FontId::Regular, desc_pt, &rest, desc_w));
            }
            for (n, line) in lines.into_iter().enumerate() {
                ui_text.draw(
                    line,
                    FontId::Regular,
                    desc_pt,
                    rect.x + pad,
                    top - medal_r * 2.0 - 16.0 * s - n as f32 * 14.0 * s,
                    AlignX::Left,
                    AlignY::Center,
                    MUTED,
                    235,
                    false,
                );
            }

            // Progress pips (one per level) on the left, price pill on the right.
            let row_y = rect.y + pad + 12.0 * s;
            let pip = 10.0 * s;
            let pip_gap = 5.0 * s;
            for p in 0..def.max_level as usize {
                let lit = p < level as usize;
                let col = if lit {
                    linear_rgba(def.accent, 255, 1.0)
                } else {
                    linear_rgba([60, 72, 94], 220, 1.0)
                };
                ui_alpha.rect(rect.x + pad + p as f32 * (pip + pip_gap), row_y - pip * 0.5, pip, pip, col);
            }
            let (price, price_col, pill_fill) = match cost {
                None => ("MAX".to_string(), SUCCESS, mix_rgb(PANEL, SUCCESS, 0.25)),
                Some(c) if affordable => (
                    format!("BUY {}", format_score_commas(c)),
                    BACKGROUND,
                    GOLD,
                ),
                Some(c) => (
                    format!("COST {}", format_score_commas(c)),
                    MUTED,
                    [22, 32, 48],
                ),
            };
            let pill_w = 112.0 * s;
            let pill_h = 26.0 * s;
            let pill = UiRect::new(rect.x + rect.w - pad - pill_w, row_y - pill_h * 0.5, pill_w, pill_h);
            draw_panel(
                ui_alpha,
                pill,
                pill_h * 0.5,
                if affordable { 1.4 } else { 1.0 },
                pill_fill,
                235,
                if affordable { GOLD } else { [70, 84, 104] },
                if affordable { 200 } else { 120 },
                0.0,
            );
            ui_text.draw(
                price,
                FontId::Bold,
                pt_px(11.5, s, 9.5),
                pill.x + pill.w * 0.5,
                row_y,
                AlignX::Center,
                AlignY::Center,
                price_col,
                255,
                false,
            );
        }
    }

    fn draw_skins_tab(
        &self,
        l: &HangarLayout,
        ui_alpha: &mut SdfBatch,
        ui_add: &mut SdfBatch,
        ui_text: &mut TextBatch,
        fonts: &FontPack,
    ) {
        let s = l.s;
        let selected_id = self.selected_id();
        let mut unlocked_n = 0usize;

        for (idx, (rect, sid)) in l.cards.iter().enumerate() {
            let Some(skin) = get_skin(sid) else {
                continue;
            };
            let unlocked = skin_is_unlocked(&self.progress, sid);
            if unlocked {
                unlocked_n += 1;
            }
            let is_selected = *sid == selected_id;
            let is_cursor = idx == self.cursor;
            let is_hovered =
                self.has_pointer && rect.contains(self.hovered_pos[0], self.hovered_pos[1]);

            if is_cursor {
                let pad = 3.0 * s;
                ui_alpha.panel_outline(
                    rect.x - pad,
                    rect.y - pad,
                    rect.w + 2.0 * pad,
                    rect.h + 2.0 * pad,
                    10.0 * s,
                    2.6,
                    linear_rgba(ACCENT, 240, 1.0),
                );
            }

            let card_bg = if is_selected {
                mix_rgb(PANEL, skin.palette.accent, 0.22)
            } else if is_hovered {
                mix_rgb(PANEL, ACCENT, 0.14)
            } else {
                mix_rgb(PANEL, [24, 38, 60], 0.35)
            };
            let border = if is_selected {
                skin.palette.accent
            } else if unlocked {
                mix_rgb(ACCENT, [255, 255, 255], 0.15)
            } else {
                [80, 92, 112]
            };
            draw_panel(
                ui_alpha,
                *rect,
                8.0 * s,
                if is_selected { 2.0 } else { 1.4 },
                card_bg,
                225,
                border,
                if is_selected { 230 } else { 105 },
                3.0 * s,
            );

            let pad = 12.0 * s;
            let plate_w = rect.w * 0.27;
            let plate_x = rect.x + rect.w - pad - plate_w;
            let left_w = (plate_x - 8.0 * s - (rect.x + pad)).max(40.0);
            let plate_bottom = rect.y + 44.0 * s;
            let plate_top = rect.y + rect.h - pad;
            let plate_h = (plate_top - plate_bottom).max(36.0);

            // Title + fit
            let name_px = pt_px(15.5, s, 11.0);
            let fit_name = fonts.fit_text(FontId::Head, name_px, skin.name, left_w);
            ui_text.draw(
                fit_name,
                FontId::Head,
                name_px,
                rect.x + pad,
                rect.y + rect.h - pad - 2.0 * s,
                AlignX::Left,
                AlignY::Top,
                if unlocked { TEXT } else { MUTED },
                255,
                true,
            );

            let (status_icon, chip_txt, chip_col) = if is_selected {
                (IconId::SkinSelected, "SELECTED", ACCENT)
            } else if unlocked {
                (IconId::SkinUnlocked, "UNLOCKED", SUCCESS)
            } else {
                (IconId::SkinLocked, "LOCKED", DANGER)
            };
            let chip_rect = UiRect::new(
                rect.x + pad + 18.0 * s,
                rect.y + rect.h - pad - 44.0 * s,
                (90.0 * s).min((left_w - 18.0 * s).max(40.0 * s)),
                19.0 * s,
            );
            draw_icon(
                status_icon,
                rect.x + pad + 8.0 * s,
                chip_rect.y + chip_rect.h * 0.5,
                8.0 * s,
                chip_col,
                1.0,
                self.t,
                self.t == 0.0,
                ui_alpha,
                ui_add,
            );
            draw_chip(
                ui_alpha,
                ui_text,
                chip_rect,
                chip_txt,
                is_selected,
                false,
                chip_col,
                pt_px(9.5, s, 8.0),
                s,
                1.0,
            );

            // Preview plate
            let plate = UiRect::new(plate_x, plate_bottom, plate_w, plate_h);
            draw_panel(
                ui_alpha,
                plate,
                6.0 * s,
                1.2,
                BACKGROUND,
                235,
                if unlocked {
                    skin.palette.glow
                } else {
                    [70, 82, 100]
                },
                if is_selected { 170 } else { 70 },
                0.0,
            );
            let (pcx, pcy) = plate.center();
            let pscale = (plate_w.min(plate_h) / 46.0).clamp(0.75, 1.35);
            if unlocked {
                ui_add.glow(
                    pcx,
                    pcy,
                    18.0 * pscale,
                    1.6,
                    linear_rgba(skin.palette.glow, if is_selected { 130 } else { 75 }, 1.2),
                );
            }
            draw_character_preview(
                ui_alpha,
                ui_add,
                pcx,
                pcy,
                pscale,
                self.t,
                is_selected,
                !unlocked,
                &skin.palette,
            );

            // Unlock rule icon + concise rule badge at bottom of card
            let (rule_icon, rule_col) = match skin.unlock {
                UnlockRule::Default => (IconId::SkinUnlocked, SUCCESS),
                UnlockRule::Score(_) => (IconId::UnlockScore, GOLD),
                UnlockRule::Wave(_) => (IconId::UnlockWave, ACCENT),
                UnlockRule::Bosses(_) => (IconId::UnlockBoss, [194, 132, 255]),
                UnlockRule::Kills(_) => (IconId::UnlockKills, DANGER),
                UnlockRule::Achievement(_) => (IconId::UnlockAch, SUCCESS),
            };
            draw_icon(
                rule_icon,
                rect.x + pad + 7.5 * s,
                rect.y + 15.0 * s,
                7.2 * s,
                if unlocked { rule_col } else { MUTED },
                1.0,
                self.t,
                self.t == 0.0,
                ui_alpha,
                ui_add,
            );
            let hint = unlock_hint(skin);
            let hint_px = pt_px(10.5, s, 8.5);
            let hint_x = rect.x + pad + 18.0 * s;
            let hint_w = (rect.w - 2.0 * pad - 18.0 * s).max(40.0);
            let lines = fonts.wrap_lines(FontId::Regular, hint_px, &hint, hint_w);
            // Two lines at most. Anything beyond the second is folded into it with an ellipsis.
            let shown: Vec<String> = if lines.len() <= 2 {
                lines
            } else {
                let rest = lines[1..].join(" ");
                vec![
                    lines[0].clone(),
                    fonts.fit_text(FontId::Regular, hint_px, &rest, hint_w),
                ]
            };
            let line_step = hint_px * 1.15;
            for (li, line) in shown.iter().enumerate() {
                ui_text.draw(
                    line.as_str(),
                    FontId::Regular,
                    hint_px,
                    hint_x,
                    rect.y + 8.0 * s + ((shown.len() - 1 - li) as f32) * line_step,
                    AlignX::Left,
                    AlignY::Bottom,
                    if unlocked { [180, 200, 224] } else { MUTED },
                    230,
                    false,
                );
            }
        }

        let sel_name = get_skin(selected_id)
            .map(|s| s.name)
            .unwrap_or("Standard Pod");
        let band = format!(
            "Selected: {sel_name}   |   {unlocked_n} of {} unlocked",
            SKINS.len()
        );
        ui_text.draw(
            band,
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
        _ => {
            sdf.ring(x, y, r, r, r * 0.2, c);
            sdf.circle(x, y, r * 0.38, c);
        }
    }
}
