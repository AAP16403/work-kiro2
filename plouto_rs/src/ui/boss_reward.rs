use std::f32::consts::TAU;

use crate::sim::families::{EVOLUTION_POINTS, SET_AT};
use crate::sim::items::{Tag, TAGS};
use crate::input::glyphs::InputDevice;
use crate::render::icons::mutations::draw_mutation_icon;
use crate::render::icons::{draw_icon, IconId};
use crate::render::sdf::{linear_rgba_f, mix_rgb, SdfBatch};
use crate::render::text::{AlignX, AlignY, FontId, FontPack, TextBatch};
use crate::sim::mutations::{
    level_effect, max_stacks, mutation_def, MutationOffer, MutationState, Rarity, EVOLUTIONS,
};
use crate::sim::power::{is_milestone, LEVEL_DAMAGE, LEVEL_HULL};
use crate::sim::rpg::{
    category_color, reward_category, ActiveTempReward, PermRewardDef, TempRewardDef,
};
use crate::sim::{achievements::BOSS_KINDS, config::enemy_color, enemy::boss_title};
use crate::ui::families::{bonus_text, draw_track, reach_text};
use crate::ui::theme::{draw_panel, ui_density, UiRect, MUTED, TEXT};

const VICTORY_GOLD: [u8; 3] = [255, 203, 125];
const EVOLUTION_GOLD: [u8; 3] = [255, 214, 120];
/// Picks just after the cards appear are ignored, so a double click cannot take a second card.
const ARM_S: f32 = 0.35;
/// Space under the mutation cards for the reroll button.
const MUTATION_FOOTER: f32 = 34.0;

// ---------------------------------------------------------------------------
// Boss Reward Selection Screen (2-step: Temp Boon -> Perm Upgrade)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BossRewardStep {
    TempBoon,
    PermUpgrade,
    MutationDraft,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewardCardEntry {
    pub key: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    pub duration: i32,
    pub tag: String,
    pub category: &'static str,
    pub accent: [u8; 3],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BossRewardAction {
    None,
    TempPicked {
        key: &'static str,
        duration: i32,
    },
    PermPicked {
        key: &'static str,
    },
    /// Replace the open mutation draft (the app checks and spends the reroll).
    MutationReroll,
    MutationPicked {
        key: &'static str,
    },
}

/// Extras for a mutation draft card: rarity, level pips, evolution frame, synergy badge and hint.
#[derive(Debug, Clone, PartialEq, Eq)]
struct MutationCardMeta {
    evolution: bool,
    owned: u8,
    tag: Tag,
    max: u8,
    /// Family points now and after the pick.
    points: (u32, u32),
    /// What the pick reaches: a set bonus or the run's doctrine.
    reaches: Option<String>,
    hint: Option<String>,
    rarity: Rarity,
    /// Levels this card adds, after the cap.
    gain: u8,
    /// Effect at the current level (empty when new) and at the resulting level.
    now: String,
    next: String,
}

pub struct BossRewardScreen {
    pub step: BossRewardStep,
    pub temp_cards: Vec<RewardCardEntry>,
    pub perm_cards: Vec<RewardCardEntry>,
    pub mutation_cards: Vec<RewardCardEntry>,
    mutation_meta: Vec<MutationCardMeta>,
    /// Rerolls the player can still spend on mutation drafts this run.
    pub rerolls_left: u8,
    draft_level: Option<i32>,
    selected_idx: usize,
    hovered_idx: Option<usize>,
    lifts: [f32; 3],
    enters: [f32; 3],
    panel_enter: f32,
    t: f32,
    hovered_pos: [f32; 2],
    has_pointer: bool,
    boss_name: String,
    victory_color: [u8; 3],
    cleared_wave: Option<i32>,
    picked_boon: Option<&'static str>,
    pub input_device: InputDevice,
    /// The run's family points and doctrine, set before a draft opens.
    pub families: crate::sim::families::FamilyState,
}

impl Default for BossRewardScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl BossRewardScreen {
    pub fn new() -> Self {
        Self {
            step: BossRewardStep::TempBoon,
            temp_cards: Vec::new(),
            perm_cards: Vec::new(),
            mutation_cards: Vec::new(),
            mutation_meta: Vec::new(),
            rerolls_left: 0,
            draft_level: None,
            selected_idx: 0,
            hovered_idx: None,
            lifts: [0.0; 3],
            enters: [0.0; 3],
            panel_enter: 0.0,
            t: 0.0,
            hovered_pos: [0.0, 0.0],
            has_pointer: false,
            boss_name: String::new(),
            victory_color: VICTORY_GOLD,
            cleared_wave: None,
            picked_boon: None,
            input_device: InputDevice::KeyboardMouse,
            families: Default::default(),
        }
    }

    pub fn open(&mut self, temps: &[&'static TempRewardDef], perms: &[&'static PermRewardDef]) {
        self.open_with_context(temps, perms, &[], &[]);
    }

    pub fn open_with_context(
        &mut self,
        temps: &[&'static TempRewardDef],
        perms: &[&'static PermRewardDef],
        active_temp: &[ActiveTempReward],
        run_perms: &[String],
    ) {
        self.step = BossRewardStep::TempBoon;
        self.draft_level = None;
        self.mutation_cards.clear();
        self.boss_name.clear();
        self.victory_color = VICTORY_GOLD;
        self.cleared_wave = None;
        self.picked_boon = None;
        self.temp_cards = temps
            .iter()
            .map(|r| {
                let cat = reward_category(r.key);
                let tag = active_temp
                    .iter()
                    .find(|active| active.key == r.key)
                    .map(|active| {
                        format!(
                            "ACTIVE {} / PICK {}",
                            active.waves_left,
                            active.waves_left.max(r.duration)
                        )
                    })
                    .unwrap_or_else(|| format!("{} WAVES", r.duration));
                RewardCardEntry {
                    key: r.key,
                    title: r.title,
                    desc: r.desc,
                    duration: r.duration,
                    tag,
                    category: cat,
                    accent: category_color(cat),
                }
            })
            .collect();
        self.perm_cards = perms
            .iter()
            .map(|r| {
                let cat = reward_category(r.key);
                let owned = run_perms.iter().filter(|key| key.as_str() == r.key).count();
                let tag = if cat == "RELIC" {
                    "FOR THIS RUN".to_string()
                } else if r.key == "perm_shield" {
                    "ON CLAIM".to_string()
                } else if r.key == "perm_double_dash" {
                    "FOR THIS RUN".to_string()
                } else if owned == 0 {
                    "NEW · STACKABLE".to_string()
                } else {
                    format!("STACK {owned} to {}", owned + 1)
                };
                RewardCardEntry {
                    key: r.key,
                    title: r.title,
                    desc: r.desc,
                    duration: 0,
                    tag,
                    category: cat,
                    accent: category_color(cat),
                }
            })
            .collect();
        self.reset_anim();
        // If no temp options exist (edge fallback), advance immediately
        if self.temp_cards.is_empty() && !self.perm_cards.is_empty() {
            self.step = BossRewardStep::PermUpgrade;
        }
    }

    pub fn open_mutation_draft(&mut self, offer: &MutationOffer, owned: &MutationState) {
        self.step = BossRewardStep::MutationDraft;
        self.draft_level = Some(offer.triggered_level);
        self.boss_name.clear();
        self.victory_color = [110, 242, 212];
        self.cleared_wave = None;
        self.picked_boon = None;
        self.temp_cards.clear();
        self.perm_cards.clear();
        self.mutation_cards.clear();
        self.mutation_meta.clear();
        for (index, m) in offer.options.iter().enumerate() {
            let cur = owned.stacks_of(m.key);
            let evo = EVOLUTIONS.iter().find(|e| e.def.key == m.key);
            let tag = if evo.is_some() {
                "READY TO FUSE"
            } else if cur == 0 {
                "NEW"
            } else {
                "UPGRADE"
            };
            let hint = match evo {
                // The recipe names both parents; the base is always at max stacks.
                Some(e) => Some(format!(
                    "{} III + {}",
                    title_of(e.base),
                    title_of(e.catalyst)
                )),
                None => EVOLUTIONS
                    .iter()
                    .find(|e| e.base == m.key)
                    .map(|e| format!("Evolves with {}", title_of(e.catalyst)))
                    .or_else(|| {
                        EVOLUTIONS
                            .iter()
                            .find(|e| e.catalyst == m.key)
                            .map(|e| format!("Evolves with {}", title_of(e.base)))
                    }),
            };
            let rarity = offer.rarities.get(index).copied().unwrap_or_default();
            let max = max_stacks(m.key);
            let gain = rarity.levels().min(max.saturating_sub(cur)).max(1);
            let resulting = (cur + gain).min(max);
            let have = self.families.points(m.tag);
            let adds = if evo.is_some() { EVOLUTION_POINTS } else { u32::from(gain) };
            let after = if TAGS.contains(&m.tag) { have + adds } else { have };
            let reaches = TAGS
                .contains(&m.tag)
                .then(|| reach_text(m.tag, have, after, self.families.doctrine.is_none()))
                .flatten();
            self.mutation_meta.push(MutationCardMeta {
                evolution: evo.is_some(),
                owned: cur,
                max,
                tag: m.tag,
                points: (have, after),
                reaches,
                hint,
                rarity,
                gain,
                now: level_effect(m.key, cur),
                next: level_effect(m.key, resulting),
            });
            self.mutation_cards.push(RewardCardEntry {
                key: m.key,
                title: m.title,
                desc: m.desc,
                duration: 0,
                tag: tag.to_string(),
                category: m.tag.label(),
                accent: m.accent,
            });
        }
        self.reset_anim();
    }

    /// Extra room under the mutation cards for the reroll button.
    fn footer(&self) -> f32 {
        if self.step == BossRewardStep::MutationDraft {
            MUTATION_FOOTER
        } else {
            0.0
        }
    }

    /// For a continued run whose boon was already taken: opens on the upgrade.
    pub fn skip_boon(&mut self, key: &str) {
        if self.step != BossRewardStep::TempBoon {
            return;
        }
        self.picked_boon = self.temp_cards.iter().find(|c| c.key == key).map(|c| c.title);
        self.step = BossRewardStep::PermUpgrade;
        self.reset_anim();
    }

    pub fn set_victory(&mut self, wave: i32, boss_name: &str, colorblind: bool) {
        self.cleared_wave = Some(wave);
        self.boss_name = boss_name.to_string();
        if let Some(behavior) = BOSS_KINDS
            .iter()
            .find(|behavior| boss_title(behavior) == boss_name)
        {
            self.victory_color = mix_rgb(VICTORY_GOLD, enemy_color(behavior, colorblind), 0.65);
        }
    }

    fn reset_anim(&mut self) {
        self.selected_idx = 0;
        self.hovered_idx = None;
        self.lifts = [0.0; 3];
        self.enters = [0.0; 3];
        self.panel_enter = 0.0;
        self.t = 0.0;
        self.has_pointer = false;
    }

    pub fn active_cards(&self) -> &[RewardCardEntry] {
        match self.step {
            BossRewardStep::TempBoon => &self.temp_cards,
            BossRewardStep::PermUpgrade => &self.perm_cards,
            BossRewardStep::MutationDraft => &self.mutation_cards,
        }
    }

    pub fn update(&mut self, dt: f32, view_w: u32, view_h: u32, reduce_motion: bool) {
        self.t += dt;
        if reduce_motion {
            self.panel_enter = 1.0;
            self.enters = [1.0; 3];
        } else {
            self.panel_enter = (self.t / 0.20).clamp(0.0, 1.0);
            for i in 0..3 {
                let delay = (i as f32) * 0.07;
                self.enters[i] = ((self.t - delay) / 0.22).clamp(0.0, 1.0);
            }
        }
        let layout = RewardLayout::new(view_w, view_h, self.active_cards().len(), self.footer());
        self.hovered_idx = if self.has_pointer {
            layout
                .cards
                .iter()
                .position(|r| r.contains(self.hovered_pos[0], self.hovered_pos[1]))
        } else {
            None
        };
        for i in 0..3 {
            let target = if self.hovered_idx.unwrap_or(self.selected_idx) == i {
                1.0
            } else {
                0.0
            };
            if reduce_motion {
                self.lifts[i] = target;
            } else {
                let k = (dt * 14.0).clamp(0.0, 1.0);
                self.lifts[i] += (target - self.lifts[i]) * k;
            }
        }
    }

    pub fn on_mouse_move(&mut self, x: f32, y: f32) {
        self.hovered_pos = [x, y];
        self.has_pointer = true;
    }

    pub fn on_mouse_press(&mut self, x: f32, y: f32, view_w: u32, view_h: u32) -> BossRewardAction {
        if self.t < ARM_S {
            return BossRewardAction::None;
        }
        let layout = RewardLayout::new(view_w, view_h, self.active_cards().len(), self.footer());
        if self.step == BossRewardStep::MutationDraft && layout.reroll.contains(x, y) {
            return if self.rerolls_left > 0 {
                BossRewardAction::MutationReroll
            } else {
                BossRewardAction::None
            };
        }
        if let Some(idx) = layout.cards.iter().position(|r| r.contains(x, y)) {
            return self.pick_index(idx);
        }
        BossRewardAction::None
    }

    pub fn on_key(
        &mut self,
        num_1_3: Option<usize>,
        dir_delta: isize,
        confirm: bool,
    ) -> BossRewardAction {
        let count = self.active_cards().len();
        if count == 0 {
            return BossRewardAction::None;
        }
        let armed = self.t >= ARM_S;
        if let Some(idx) = num_1_3 {
            if armed && idx < count {
                return self.pick_index(idx);
            }
        }
        if dir_delta != 0 {
            self.has_pointer = false;
            self.hovered_idx = None;
            self.selected_idx =
                ((self.selected_idx as isize) + dir_delta).rem_euclid(count as isize) as usize;
        }
        if confirm && armed {
            return self.pick_index(self.hovered_idx.unwrap_or(self.selected_idx));
        }
        BossRewardAction::None
    }

    pub fn pick_index(&mut self, idx: usize) -> BossRewardAction {
        match self.step {
            BossRewardStep::TempBoon => {
                let Some(card) = self.temp_cards.get(idx) else {
                    return BossRewardAction::None;
                };
                let action = BossRewardAction::TempPicked {
                    key: card.key,
                    duration: card.duration,
                };
                self.picked_boon = Some(card.title);
                self.step = BossRewardStep::PermUpgrade;
                self.reset_anim();
                action
            }
            BossRewardStep::PermUpgrade => {
                let Some(card) = self.perm_cards.get(idx) else {
                    return BossRewardAction::None;
                };
                BossRewardAction::PermPicked { key: card.key }
            }
            BossRewardStep::MutationDraft => {
                let Some(card) = self.mutation_cards.get(idx) else {
                    return BossRewardAction::None;
                };
                BossRewardAction::MutationPicked { key: card.key }
            }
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
        let cards = self.active_cards();
        let layout = RewardLayout::new(view_w, view_h, cards.len(), self.footer());
        let s = layout.scale;
        let panel = layout.panel;
        let alpha = if reduce_motion { 1.0 } else { self.panel_enter };
        let cx = view_w as f32 * 0.5;
        let top = panel.y + panel.h;
        let mint = [113, 232, 206];
        let violet = [200, 158, 255];
        let victory_color = self.victory_color;
        let upgrade = self.step == BossRewardStep::PermUpgrade;
        let is_mutation = self.step == BossRewardStep::MutationDraft;
        let stage_color = if is_mutation {
            [110, 242, 212]
        } else if upgrade {
            violet
        } else {
            mint
        };
        let paint = |color, opacity| linear_rgba_f(color, opacity * alpha, 1.0);

        ui_alpha.rect(
            0.0,
            0.0,
            view_w as f32,
            view_h as f32,
            paint([5, 8, 16], 0.90),
        );
        draw_panel(
            ui_alpha,
            panel,
            17.0 * s,
            s,
            [12, 17, 29],
            (250.0 * alpha) as u8,
            [102, 114, 147],
            (165.0 * alpha) as u8,
            10.0 * s,
        );
        ui_alpha.ellipse_glow(
            cx,
            top - 64.0 * s,
            panel.w * 0.53,
            111.0 * s,
            2.0,
            paint(victory_color, 0.12),
        );
        ui_alpha.line(
            cx - 75.0 * s,
            top,
            cx + 75.0 * s,
            top,
            2.0 * s,
            paint(victory_color, 0.88),
        );
        ui_alpha.quad(
            [cx, top + 5.0 * s],
            [cx + 6.0 * s, top],
            [cx, top - 5.0 * s],
            [cx - 6.0 * s, top],
            paint(victory_color, 1.0),
        );

        let milestone = is_mutation && self.draft_level.is_some_and(is_milestone);
        // Short screens pull the headings closer together.
        let lift = |full: f32, short: f32| if layout.short { short } else { full } * s;
        let caption = if is_mutation {
            self.draft_level.map_or_else(
                || "LEVEL UP".to_string(),
                |lv| {
                    if milestone {
                        format!("MILESTONE  /  LV {lv:02}  /  ALL CARDS RARE OR BETTER")
                    } else {
                        format!("LEVEL UP  /  LV {lv:02}")
                    }
                },
            )
        } else {
            self.cleared_wave.map_or_else(
                || "BOSS DEFEATED".to_string(),
                |wave| format!("BOSS DEFEATED  /  WAVE {wave:02}"),
            )
        };
        ui_text.draw(
            caption,
            FontId::Bold,
            if milestone { 13.5 } else { 12.0 } * s,
            cx,
            top - lift(30.0, 22.0),
            AlignX::Center,
            AlignY::Center,
            if milestone {
                EVOLUTION_GOLD
            } else {
                victory_color
            },
            (255.0 * alpha) as u8,
            false,
        );
        let boss_name = if is_mutation {
            "Choose a Mutation"
        } else if self.boss_name.is_empty() {
            "Boss Salvage"
        } else {
            &self.boss_name
        };
        let title_size = if layout.compact {
            25.0
        } else if layout.short {
            27.0
        } else {
            37.0
        } * s;
        let title = fonts.fit_text(FontId::Head, title_size, boss_name, panel.w - 28.0 * s);
        ui_text.draw(
            title,
            FontId::Head,
            title_size,
            cx,
            top - lift(60.0, 47.0),
            AlignX::Center,
            AlignY::Center,
            TEXT,
            (255.0 * alpha) as u8,
            true,
        );

        let rail_y = top - 116.0 * s;
        if is_mutation {
            let gained = format!(
                "The level itself gave +{:.0}% damage and +{} hull",
                LEVEL_DAMAGE * 100.0,
                LEVEL_HULL
            );
            ui_text.draw(
                gained,
                FontId::Bold,
                13.0 * s,
                cx,
                top - lift(93.0, 71.0),
                AlignX::Center,
                AlignY::Center,
                [125, 240, 150],
                (245.0 * alpha) as u8,
                false,
            );
            let (rule, color) = match self.families.doctrine {
                Some(tag) => (
                    format!("DOCTRINE  {}: {}", tag.doctrine().0, tag.doctrine().1),
                    tag.color(),
                ),
                None => (
                    "Family bonuses at 3, 6, 9. First to 10 is your doctrine.".to_string(),
                    stage_color,
                ),
            };
            let lines = fonts.wrap_lines(FontId::Regular, 11.5 * s, &rule, panel.w - 28.0 * s);
            for (i, line) in lines.into_iter().take(2).enumerate() {
                ui_text.draw(
                    line,
                    FontId::Regular,
                    11.5 * s,
                    cx,
                    top - lift(110.0, 88.0) - i as f32 * 13.0 * s,
                    AlignX::Center,
                    AlignY::Center,
                    color,
                    (235.0 * alpha) as u8,
                    false,
                );
            }
        } else {
            let rail_w = if layout.compact { 144.0 } else { 172.0 } * s;
            ui_alpha.line(
                cx - rail_w,
                rail_y + 12.0 * s,
                cx + rail_w,
                rail_y + 12.0 * s,
                s,
                paint([75, 86, 116], 0.80),
            );
            for (index, label, color, active) in [
                (0, "1  Temporary boon", mint, !upgrade),
                (1, "2  Run upgrade", violet, upgrade),
            ] {
                let x = cx + (index as f32 - 1.0) * rail_w + (index as f32 * 2.0 - 1.0) * 4.0 * s;
                let rail = UiRect::new(x, rail_y, rail_w, 24.0 * s);
                ui_alpha.panel(
                    rail.x,
                    rail.y,
                    rail.w,
                    rail.h,
                    5.0 * s,
                    paint(if active { color } else { [21, 29, 46] }, 1.0),
                );
                ui_text.draw(
                    label,
                    FontId::Bold,
                    12.5 * s,
                    x + rail_w * 0.5,
                    rail_y + 12.0 * s,
                    AlignX::Center,
                    AlignY::Center,
                    if active { [10, 16, 27] } else { MUTED },
                    (255.0 * alpha) as u8,
                    false,
                );
            }
        }

        for (index, (card, rect)) in cards.iter().zip(layout.cards).enumerate() {
            let entry = if reduce_motion {
                1.0
            } else {
                self.enters[index.min(2)]
            };
            // Staggered entry: each card slides up while growing to full size.
            let grow = 0.94 + 0.06 * entry;
            let rect = UiRect::new(
                rect.x + rect.w * (1.0 - grow) * 0.5,
                rect.y + (1.0 - entry) * 26.0 * s,
                rect.w * grow,
                rect.h * grow,
            );
            let focus = self.lifts[index.min(2)];
            let meta = if is_mutation {
                self.mutation_meta.get(index)
            } else {
                None
            };
            self.draw_card(
                card,
                rect,
                s,
                layout.compact,
                layout.short,
                index,
                focus,
                alpha * entry,
                reduce_motion,
                meta,
                ui_alpha,
                ui_add,
                ui_text,
                fonts,
            );
        }
        if is_mutation {
            let rr = layout.reroll;
            let enabled = self.rerolls_left > 0;
            let fill = if enabled { stage_color } else { [30, 38, 56] };
            ui_alpha.panel(rr.x, rr.y, rr.w, rr.h, 6.0 * s, paint(fill, 1.0));
            let prefix = match self.input_device {
                InputDevice::KeyboardMouse => "[R]  ",
                InputDevice::Gamepad => "[Y]  ",
                InputDevice::Touch => "",
            };
            let label = format!("{prefix}REROLL  ·  {} LEFT", self.rerolls_left);
            ui_text.draw(
                label,
                FontId::Bold,
                12.0 * s,
                rr.x + rr.w * 0.5,
                rr.y + rr.h * 0.5,
                AlignX::Center,
                AlignY::Center,
                if enabled { [10, 16, 27] } else { MUTED },
                (255.0 * alpha) as u8,
                false,
            );
        }
        let instruction = if is_mutation {
            match self.input_device {
                InputDevice::KeyboardMouse => "Pick 1 mutation  ·  Click a card or press 1 / 2 / 3",
                InputDevice::Gamepad => "Pick 1 mutation  ·  D-pad to choose, A to take it",
                InputDevice::Touch => "Pick 1 mutation  ·  Tap a card",
            }
            .to_string()
        } else if let Some(boon) = self.picked_boon {
            format!("{boon} equipped  ·  Choose a run reward")
        } else if upgrade {
            "Choose a run reward".to_string()
        } else {
            "Choose a boon for the next waves".to_string()
        };
        let instruction =
            fonts.fit_text(FontId::Regular, 12.0 * s, &instruction, panel.w - 30.0 * s);
        ui_text.draw(
            instruction,
            FontId::Regular,
            12.0 * s,
            cx,
            panel.y + 21.0 * s,
            AlignX::Center,
            AlignY::Center,
            stage_color,
            (242.0 * alpha) as u8,
            false,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_card(
        &self,
        card: &RewardCardEntry,
        r: UiRect,
        s: f32,
        compact: bool,
        short: bool,
        index: usize,
        focus: f32,
        alpha: f32,
        reduce_motion: bool,
        meta: Option<&MutationCardMeta>,
        ui_alpha: &mut SdfBatch,
        ui_add: &mut SdfBatch,
        ui_text: &mut TextBatch,
        fonts: &FontPack,
    ) {
        if alpha <= 0.01 {
            return;
        }
        let tone = card.accent;
        let paint = |color, opacity| linear_rgba_f(color, opacity * alpha, 1.0);
        let evo = meta.is_some_and(|m| m.evolution);
        // Draft cards are framed in their rarity colour.
        let rarity = meta.filter(|m| !m.evolution).map(|m| m.rarity);
        let edge = match rarity {
            _ if evo => EVOLUTION_GOLD,
            Some(r) => mix_rgb(r.color(), [255, 255, 255], 0.25 * focus),
            None => mix_rgb([84, 100, 128], tone, 0.36 + focus * 0.64),
        };
        let banner = meta.map(|m| {
            if m.evolution {
                ("EVOLUTION".to_string(), EVOLUTION_GOLD)
            } else {
                let levels = if m.gain == 1 { "LEVEL" } else { "LEVELS" };
                (
                    format!("{} +{} {levels}", m.rarity.label(), m.gain),
                    m.rarity.color(),
                )
            }
        });
        let top = r.y + r.h;
        let icon_x = if compact {
            r.x + 41.0 * s
        } else if short {
            r.x + 35.0 * s
        } else {
            r.x + r.w * 0.5
        };
        let icon_y = if compact {
            r.y + r.h * 0.50
        } else if short {
            top - 46.0 * s
        } else {
            top - 89.0 * s
        };
        let icon_ring = if compact {
            27.0
        } else if short {
            22.0
        } else {
            47.0
        } * s;
        let text_x = r.x + if compact { 81.0 } else if short { 13.0 } else { 19.0 } * s;
        let text_w = r.x + r.w - text_x - if short { 11.0 } else { 17.0 } * s;

        ui_alpha.panel(
            r.x,
            r.y,
            r.w,
            r.h,
            10.0 * s,
            paint(mix_rgb([16, 23, 39], tone, 0.055 + 0.04 * focus), 1.0),
        );
        if compact || short {
            ui_alpha.ellipse_glow(icon_x, icon_y, 68.0 * s, 46.0 * s, 2.2, paint(tone, 0.23));
        } else {
            let art = UiRect::new(r.x + 1.0 * s, top - 157.0 * s, r.w - 2.0 * s, 156.0 * s);
            ui_alpha.panel(
                art.x,
                art.y,
                art.w,
                art.h,
                9.0 * s,
                paint([11, 16, 29], 1.0),
            );
            ui_alpha.ellipse_glow(icon_x, icon_y, r.w * 0.49, 67.0 * s, 2.0, paint(tone, 0.36));
            ui_alpha.line(
                r.x + 16.0 * s,
                art.y,
                r.x + r.w - 16.0 * s,
                art.y,
                s,
                paint(tone, 0.30),
            );
            for dir in [-1.0, 1.0] {
                ui_alpha.line(
                    icon_x + dir * 60.0 * s,
                    icon_y,
                    icon_x + dir * 90.0 * s,
                    icon_y,
                    s,
                    paint(tone, 0.34),
                );
            }
        }
        ui_alpha.ring(icon_x, icon_y, icon_ring, icon_ring, s, paint(tone, 0.25));
        ui_alpha.arc(
            icon_x,
            icon_y,
            icon_ring,
            1.5 * s,
            TAU * 0.12,
            TAU * 0.24,
            paint(tone, 0.80),
        );
        ui_alpha.arc(
            icon_x,
            icon_y,
            icon_ring,
            1.5 * s,
            TAU * 0.62,
            TAU * 0.24,
            paint(tone, 0.80),
        );
        // The selected card glows a little more than its neighbours.
        if focus > 0.01 {
            ui_add.glow(
                icon_x,
                icon_y,
                icon_ring * 2.6,
                2.0,
                linear_rgba_f(tone, 0.30 * focus * alpha, 1.3),
            );
        }
        let emblem_drawn = meta.is_some()
            && draw_mutation_icon(
                card.key,
                icon_x,
                icon_y,
                icon_ring * 0.72,
                tone,
                self.t + index as f32 * 0.55,
                reduce_motion,
                ui_alpha,
                ui_add,
            );
        if !emblem_drawn {
            draw_icon(
                IconId::from_reward_key(card.key)
                    .unwrap_or_else(|| IconId::from_category(card.category)),
                icon_x,
                icon_y,
                icon_ring * 0.72,
                tone,
                alpha,
                self.t + index as f32 * 0.55,
                reduce_motion,
                ui_alpha,
                ui_add,
            );
        }
        ui_alpha.panel_outline(
            r.x,
            r.y,
            r.w,
            r.h,
            10.0 * s,
            (if rarity == Some(Rarity::Epic) {
                2.4
            } else if rarity == Some(Rarity::Rare) {
                1.8
            } else {
                1.0
            } + 0.9 * focus)
                * s,
            paint(edge, 0.92),
        );
        if rarity == Some(Rarity::Epic) {
            ui_alpha.panel_outline(
                r.x - 3.0 * s,
                r.y - 3.0 * s,
                r.w + 6.0 * s,
                r.h + 6.0 * s,
                13.0 * s,
                1.2 * s,
                paint(Rarity::Epic.color(), 0.45),
            );
        }
        if evo {
            // Gold frames breathe so evolutions read as stronger than any rarity.
            let pulse = if reduce_motion {
                0.5
            } else {
                0.5 + 0.5 * (self.t * 3.0).sin()
            };
            for (out, width, strength) in [(3.0, 2.6 + 1.2 * pulse, 0.55), (7.0, 1.4, 0.25)] {
                ui_alpha.panel_outline(
                    r.x - out * s,
                    r.y - out * s,
                    r.w + 2.0 * out * s,
                    r.h + 2.0 * out * s,
                    (10.0 + out) * s,
                    width * s,
                    paint(EVOLUTION_GOLD, strength + 0.4 * pulse),
                );
            }
        }
        // Rarity label on the top edge. Stacked (portrait) cards put it beside the category.
        if let Some((label, color)) = banner.as_ref().filter(|_| !compact) {
            let w = (r.w * 0.66).min(170.0 * s);
            ui_alpha.panel(
                r.x + (r.w - w) * 0.5,
                top - 9.0 * s,
                w,
                18.0 * s,
                4.0 * s,
                paint(*color, 1.0),
            );
            ui_text.draw(
                label,
                FontId::Bold,
                11.0 * s,
                r.x + r.w * 0.5,
                top,
                AlignX::Center,
                AlignY::Center,
                [14, 14, 24],
                (255.0 * alpha) as u8,
                false,
            );
        }

        let category_x = if compact {
            text_x
        } else if short {
            r.x + 68.0 * s
        } else {
            r.x + 19.0 * s
        };
        let category_y = top - if compact { 16.0 } else if short { 28.0 } else { 24.0 } * s;
        ui_text.draw(
            card.category,
            FontId::Bold,
            11.0 * s,
            category_x,
            category_y,
            AlignX::Left,
            AlignY::Center,
            tone,
            (255.0 * alpha) as u8,
            false,
        );
        if let Some((label, color)) = banner.as_ref().filter(|_| compact) {
            ui_text.draw(
                label,
                FontId::Bold,
                11.0 * s,
                category_x + 92.0 * s,
                category_y,
                AlignX::Left,
                AlignY::Center,
                *color,
                (255.0 * alpha) as u8,
                false,
            );
        }
        if self.input_device == InputDevice::KeyboardMouse {
            let size = if compact { 16.0 } else { 22.0 } * s;
            let key_x = r.x + r.w - 31.0 * s;
            ui_alpha.panel(
                key_x,
                category_y - size * 0.5,
                size,
                size,
                4.0 * s,
                paint(tone, 0.15 + focus * 0.12),
            );
            ui_text.draw(
                (index + 1).to_string(),
                FontId::Bold,
                11.0 * s,
                key_x + size * 0.5,
                category_y,
                AlignX::Center,
                AlignY::Center,
                tone,
                (255.0 * alpha) as u8,
                false,
            );
        }

        let title_y = top - if compact { 34.0 } else if short { 52.0 } else { 180.0 } * s;
        let title_px = if compact || short { 17.0 } else { 21.0 } * s;
        let (title_x, title_w) = if short {
            (category_x, r.x + r.w - category_x - 9.0 * s)
        } else {
            (text_x, text_w)
        };
        ui_text.draw(
            fonts.fit_text(FontId::Bold, title_px, card.title, title_w),
            FontId::Bold,
            title_px,
            title_x,
            title_y,
            AlignX::Left,
            AlignY::Center,
            TEXT,
            (255.0 * alpha) as u8,
            true,
        );
        let desc_px = if compact || short { 13.0 } else { 15.5 } * s;
        let desc_y = if short {
            top - 80.0 * s
        } else {
            title_y - if compact { 13.0 } else { 19.0 } * s
        };
        let line_height = if compact || short { 15.0 } else { 18.0 } * s;
        for (line, text) in fonts
            .wrap_lines(FontId::Regular, desc_px, card.desc, text_w)
            .into_iter()
            .enumerate()
        {
            ui_text.draw(
                text,
                FontId::Regular,
                desc_px,
                text_x,
                desc_y - line as f32 * line_height,
                AlignX::Left,
                AlignY::Top,
                [196, 210, 229],
                (255.0 * alpha) as u8,
                false,
            );
        }
        ui_text.draw(
            &card.tag,
            FontId::Bold,
            10.5 * s,
            text_x,
            r.y + 15.0 * s,
            AlignX::Left,
            AlignY::Center,
            tone,
            (255.0 * alpha) as u8,
            false,
        );
        let Some(m) = meta else {
            return;
        };
        // Level pips: filled for owned levels, rings for the ones this pick fills.
        let pip_y = r.y + 15.0 * s;
        if m.max > 3 {
            ui_text.draw(
                format!("LV {}/{}", m.owned, m.max),
                FontId::Bold,
                11.0 * s,
                r.x + r.w - 14.0 * s,
                pip_y,
                AlignX::Right,
                AlignY::Center,
                tone,
                (255.0 * alpha) as u8,
                false,
            );
        } else {
            for k in 0..m.max {
                let px = r.x + r.w - (20.0 + (m.max - 1 - k) as f32 * 12.0) * s;
                if k < m.owned {
                    ui_alpha.circle(px, pip_y, 3.8 * s, paint(tone, 1.0));
                } else if k < m.owned + m.gain {
                    ui_alpha.ring(px, pip_y, 3.8 * s, 3.8 * s, 1.2 * s, paint(tone, 0.9));
                } else {
                    ui_alpha.circle(px, pip_y, 3.8 * s, paint([40, 50, 72], 1.0));
                }
            }
        }
        // What the pick changes: "NOW a > NEXT b", split over two lines when it is too long.
        if !m.next.is_empty() {
            let px = if compact || short { 12.0 } else { 13.0 } * s;
            // The bottom line of the block sits above the hint (desktop) or the tag.
            let base = r.y + if compact || short { 33.0 } else { 54.0 } * s;
            let white = [240, 248, 255];
            let next = if m.now.is_empty() {
                format!("NEW  >  {}", m.next)
            } else {
                format!("NOW {}  >  NEXT {}", m.now, m.next)
            };
            let lines = if fonts.measure(FontId::Bold, px, &next).0 <= text_w {
                vec![next]
            } else {
                vec![format!("NOW {}", m.now), format!("> NEXT {}", m.next)]
            };
            let count = lines.len();
            for (i, line) in lines.into_iter().enumerate() {
                ui_text.draw(
                    fonts.fit_text(FontId::Bold, px, &line, text_w),
                    FontId::Bold,
                    px,
                    text_x,
                    base + (count - 1 - i) as f32 * px * 1.25,
                    AlignX::Left,
                    AlignY::Center,
                    white,
                    (255.0 * alpha) as u8,
                    false,
                );
            }
        }
        // The family: points now and after the pick on a ten-step track, and the bonus it reaches
        // or the next one.
        if TAGS.contains(&m.tag) {
            let (have, after) = m.points;
            let family = m.tag.color();
            let (track_y, row_y, note_y) = if compact {
                (60.0, 64.0, 80.0)
            } else if short {
                (66.0, 70.0, 86.0)
            } else {
                (99.0, 118.0, 84.0)
            };
            let left = r.x + if compact { 81.0 } else if short { 13.0 } else { 19.0 } * s;
            let right = r.x + r.w - if short { 11.0 } else { 17.0 } * s;
            let points = if compact || short {
                format!("{have} > {after}")
            } else {
                format!("{}  {have} > {after} points", m.tag.label())
            };
            let px = 12.0 * s;
            ui_text.draw(
                points,
                FontId::Bold,
                px,
                left,
                r.y + row_y * s,
                AlignX::Left,
                AlignY::Center,
                family,
                (255.0 * alpha) as u8,
                false,
            );
            let track_x = if compact || short { left + 50.0 * s } else { left };
            let track = UiRect::new(track_x, r.y + track_y * s, right - track_x, 7.0 * s);
            draw_track(ui_alpha, track, have, after, family, alpha);
            let (note, color) = match &m.reaches {
                Some(text) => (text.clone(), EVOLUTION_GOLD),
                None => match SET_AT.iter().position(|&at| after < at) {
                    Some(i) => (format!("Next at {}: {}", SET_AT[i], bonus_text(m.tag, i)), MUTED),
                    None => ("All set bonuses reached".to_string(), MUTED),
                },
            };
            // The bonus by name; shrunk a little before it is cut.
            let width = right - left;
            let want = fonts.measure(FontId::Bold, 11.5 * s, &note).0;
            let px = 11.5 * s * (width / want.max(1.0)).clamp(0.85, 1.0);
            ui_text.draw(
                fonts.fit_text(FontId::Bold, px, &note, width),
                FontId::Bold,
                px,
                left,
                r.y + note_y * s,
                AlignX::Left,
                AlignY::Center,
                color,
                (255.0 * alpha) as u8,
                false,
            );
        }
        // Hint line: the recipe for an evolution, or the partner that unlocks one.
        // Compact and short cards have no room for it.
        if let Some(hint) = m.hint.as_ref().filter(|_| !compact && !short) {
            let color = if evo { EVOLUTION_GOLD } else { tone };
            ui_text.draw(
                fonts.fit_text(FontId::Regular, 11.5 * s, hint, text_w),
                FontId::Regular,
                11.5 * s,
                text_x,
                r.y + 33.0 * s,
                AlignX::Left,
                AlignY::Center,
                color,
                (235.0 * alpha) as u8,
                false,
            );
        }
    }
}

/// Display title for a mutation key, falling back to the key itself.
fn title_of(key: &str) -> &str {
    mutation_def(key).map_or(key, |def| def.title)
}

struct RewardLayout {
    scale: f32,
    compact: bool,
    short: bool,
    panel: UiRect,
    cards: Vec<UiRect>,
    reroll: UiRect,
}

impl RewardLayout {
    /// `footer` is extra design height under the cards (the mutation reroll row).
    fn new(width: u32, height: u32, count: usize, footer: f32) -> Self {
        let w = width.max(1) as f32;
        let h = height.max(1) as f32;
        let compact = w < h * 1.25;
        let mutation = footer > 0.0;
        // Landscape phones are too short for the tall cards.
        let short = mutation && !compact && h / ui_density() < 520.0;
        let slots = count.max(1) as f32;
        let design_w = if compact {
            386.0
        } else if short {
            790.0
        } else {
            864.0
        };
        let gap = if compact { 8.0 } else { 14.0 };
        let card_h = match (compact, short, mutation) {
            (true, _, false) => 114.0,
            (true, _, true) => 178.0,
            (false, true, _) => 240.0,
            (false, false, false) => 302.0,
            (false, false, true) => 396.0,
        };
        let grid_h = if compact {
            card_h * slots + gap * (slots - 1.0)
        } else {
            card_h
        };
        // Space for the headings above the cards and the instruction below them.
        let chrome = if short { 150.0 } else { 172.0 };
        let design_h = chrome + grid_h + footer;
        let margin = if short { 8.0 } else { 24.0 };
        let scale = (w / (design_w + margin))
            .min(h / (design_h + margin))
            .min(1.35 * ui_density());
        let panel = UiRect::new(
            (w - design_w * scale) * 0.5,
            (h - design_h * scale) * 0.5,
            design_w * scale,
            design_h * scale,
        );
        let card_w = if compact {
            design_w - 28.0
        } else {
            (design_w - 36.0 - gap * (slots - 1.0)) / slots
        };
        let cards = (0..count)
            .map(|index| {
                let x = if compact {
                    14.0
                } else {
                    18.0 + index as f32 * (card_w + gap)
                };
                let y = 42.0
                    + footer
                    + if compact {
                        (count - index - 1) as f32 * (card_h + gap)
                    } else {
                        0.0
                    };
                UiRect::new(
                    panel.x + x * scale,
                    panel.y + y * scale,
                    card_w * scale,
                    card_h * scale,
                )
            })
            .collect();
        // Centred under the cards, above the instruction line.
        let reroll_w = 168.0;
        let reroll = UiRect::new(
            panel.x + (design_w * 0.5 - reroll_w * 0.5) * scale,
            panel.y + 44.0 * scale,
            reroll_w * scale,
            24.0 * scale,
        );
        Self {
            scale,
            compact,
            short,
            panel,
            cards,
            reroll,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::rpg::{PERM_REWARD_POOL, TEMP_REWARD_POOL};

    #[test]
    fn long_effect_text_and_touch_targets_fit_both_reward_layouts() {
        let fonts = FontPack::load().expect("game fonts");
        let temps: Vec<_> = TEMP_REWARD_POOL.iter().take(3).collect();
        let perms: Vec<_> = PERM_REWARD_POOL
            .iter()
            .filter(|reward| {
                matches!(
                    reward.key,
                    "relic_rangefinder" | "perm_crit" | "perm_double_dash"
                )
            })
            .collect();
        for (width, height) in [(1280, 720), (640, 360), (360, 640)] {
            let mut screen = BossRewardScreen::new();
            screen.open(&temps, &perms);
            screen.update(ARM_S, width, height, true);
            let layout = RewardLayout::new(width, height, 3, 0.0);
            let second = layout.cards[1];
            assert_eq!(
                screen.on_mouse_press(
                    second.x + second.w * 0.5,
                    second.y + second.h * 0.5,
                    width,
                    height
                ),
                BossRewardAction::TempPicked {
                    key: temps[1].key,
                    duration: temps[1].duration
                },
            );

            let mut text = TextBatch::default();
            screen.draw(
                &mut SdfBatch::default(),
                &mut SdfBatch::default(),
                &mut text,
                &fonts,
                width,
                height,
                true,
            );
            let rangefinder = perms
                .iter()
                .position(|reward| reward.key == "relic_rangefinder")
                .unwrap();
            let card = layout.cards[rangefinder];
            let lines: Vec<_> = text
                .items
                .iter()
                .filter(|item| item.align_y == AlignY::Top && card.contains(item.x, item.y))
                .collect();
            assert!(!lines.is_empty());
            assert!(lines
                .iter()
                .all(|item| item.y - item.size_px > card.y + 21.0 * layout.scale));
            screen.update(ARM_S, width, height, true);
            assert_eq!(
                screen.on_mouse_press(card.x + card.w * 0.5, card.y + card.h * 0.5, width, height),
                BossRewardAction::PermPicked {
                    key: "relic_rangefinder"
                },
            );
        }
    }
}
