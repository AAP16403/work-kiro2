//! The salvage station: a shopkeeper robot, six wares, the player's items and a preview of what a
//! choice changes. The screen only reports what the player asked for; the app applies it to the sim.

use crate::input::glyphs::InputDevice;
use crate::render::icons::items::draw_item_icon;
use crate::render::icons::mutations::draw_mutation_icon;
use crate::render::icons::{draw_icon, IconId};
use crate::render::sdf::{linear_rgba, mix_rgb, SdfBatch};
use crate::render::text::{AlignX, AlignY, FontId, FontPack, TextBatch};
use crate::sim::families::{self, DOCTRINE_AT, SET_AT};
use crate::sim::items::{Stat, Tag, ITEMS, TAGS};
use crate::sim::mutations::{level_effect, mutation_def};
use crate::sim::rpg::PERM_REWARD_POOL;
use crate::sim::shop::{self, Offer, SLOTS};
use crate::sim::state::SimState;
use crate::ui::families::{bonus_text, doctrine, reach_text};
use crate::ui::theme::{
    draw_panel, ui_density, ui_safe_rect, UiRect, ACCENT, GOLD, MUTED, PANEL, TEXT,
};

/// The layout is drawn on this design surface and scaled to fit.
const DW: f32 = 1040.0;
const DH: f32 = 560.0;
const CARD_W: f32 = 166.0;
const CARD_STEP: f32 = 174.8;
const CHIP: f32 = 44.0;
const CHIPS_SHOWN: usize = 14;
/// Presses just after the screen opens are ignored.
const ARM_S: f32 = 0.35;
const SAY_S: f32 = 4.0;
/// How long a fresh remark covers the set bonuses.
const SAY_FIRST_S: f32 = 1.8;
/// A second press this long after the first one sells.
const SELL_CONFIRM_S: f32 = 0.35;
const GOOD: [u8; 3] = [120, 232, 150];
const BAD: [u8; 3] = [255, 118, 110];
const CURSE: [u8; 3] = [232, 84, 150];
const TIER_COLORS: [[u8; 3]; 4] = [[158, 190, 214], [110, 214, 140], [178, 140, 255], GOLD];
const SCRAP: [u8; 3] = [255, 196, 92];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShopAction {
    None,
    Buy(u8),
    Lock(u8),
    Reroll,
    Sell(u8),
    Leave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Card(usize),
    Lock(usize),
    /// Position in the list of owned items.
    Item(usize),
    /// Position in the list of owned tags.
    Tag(usize),
    SellButton,
    Reroll,
    Leave,
}

/// What the shopkeeper reacts to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Say {
    Arrive,
    Bought,
    Cursed,
    TooDear,
    Reroll,
    Sold,
    Locked,
}

fn lines(say: Say) -> &'static [&'static str] {
    match say {
        Say::Arrive => &[
            "Welcome in. Mind the sparks.",
            "Back already? Good.",
            "Fresh salvage, fair prices.",
            "You look dented. Shop around.",
        ],
        Say::Bought => &["Good pick.", "Bolted on. Enjoy.", "Sold. No returns. Well, some."],
        Say::Cursed => &["You sure? It bites.", "That one whispers. Your call."],
        Say::TooDear => &["Not enough scrap for that.", "Come back with more scrap."],
        Say::Reroll => &["New shelf, coming up.", "Let me dig in the back."],
        Say::Sold => &["I'll take that off you.", "Scrap for scrap."],
        Say::Locked => &["I'll hold it for you."],
    }
}

#[derive(Debug, Clone, Default)]
struct Preview {
    title: String,
    note: String,
    /// The note says which bonus or doctrine the purchase reaches.
    reach: bool,
    /// (stat name, before, after, is better)
    rows: Vec<(&'static str, String, String, bool)>,
}

pub struct ShopScreen {
    pub focus: Focus,
    pub input_device: InputDevice,
    /// The item whose sale waits for a second press, and when the first one was.
    sell_armed: Option<(u8, f32)>,
    said: Say,
    /// Item picked in the sell list.
    picked: usize,
    page: usize,
    t: f32,
    say: &'static str,
    say_t: f32,
    say_n: usize,
    reduce_motion: bool,
    pointer: [f32; 2],
    has_pointer: bool,
    preview: Preview,
    preview_key: String,
}

impl Default for ShopScreen {
    fn default() -> Self {
        Self::new()
    }
}

/// Design coordinates (from the top left) to screen rectangles.
struct Layout {
    s: f32,
    x0: f32,
    top: f32,
}

impl Layout {
    fn new(view_w: u32, view_h: u32) -> Self {
        let safe = ui_safe_rect(view_w, view_h);
        // Desktop windows leave a border; phones need every pixel for the text.
        let (mx, my) = if safe.h / crate::ui::theme::ui_density() >= 560.0 { (56.0, 28.0) } else { (16.0, 8.0) };
        let s = (safe.w / (DW + mx)).min(safe.h / (DH + my));
        Self {
            s,
            x0: safe.x + (safe.w - DW * s) * 0.5,
            top: safe.y + (safe.h + DH * s) * 0.5,
        }
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> UiRect {
        UiRect::new(self.x0 + x * self.s, self.top - (y + h) * self.s, w * self.s, h * self.s)
    }
    fn x(&self, x: f32) -> f32 {
        self.x0 + x * self.s
    }
    fn y(&self, y: f32) -> f32 {
        self.top - y * self.s
    }
    fn px(&self, design: f32) -> f32 {
        (design * self.s).max(10.5 * ui_density())
    }
    fn card(&self, i: usize) -> UiRect {
        self.rect(i as f32 * CARD_STEP, 92.0, CARD_W, 284.0)
    }
    fn price(&self, i: usize) -> UiRect {
        self.rect(i as f32 * CARD_STEP + 8.0, 330.0, CARD_W - 16.0, 40.0)
    }
    fn lock(&self, i: usize) -> UiRect {
        self.rect(i as f32 * CARD_STEP + 8.0, 381.0, CARD_W - 16.0, 34.0)
    }
    fn tag(&self, k: usize) -> UiRect {
        let (col, row) = (k % TAG_COLS, k / TAG_COLS);
        self.rect(590.0 + col as f32 * 89.0, 43.0 + row as f32 * 21.0, 85.0, 18.0)
    }
    fn chip(&self, slot: usize) -> UiRect {
        self.rect(24.0 + slot as f32 * (CHIP + 3.0), 494.0, CHIP, CHIP)
    }
    fn prev_page(&self) -> UiRect {
        self.rect(0.0, 494.0, 20.0, CHIP)
    }
    fn next_page(&self) -> UiRect {
        self.rect(24.0 + CHIPS_SHOWN as f32 * (CHIP + 3.0), 494.0, 20.0, CHIP)
    }
    fn sell(&self) -> UiRect {
        self.rect(890.0, 428.0, 142.0, 40.0)
    }
    fn reroll(&self) -> UiRect {
        self.rect(712.0, 488.0, 176.0, 50.0)
    }
    fn leave(&self) -> UiRect {
        self.rect(898.0, 488.0, 142.0, 50.0)
    }
}

const TAG_COLS: usize = 3;

/// The families the run has points in, from every source, in catalogue order.
fn owned_tags(sim: &SimState) -> Vec<Tag> {
    TAGS.into_iter().filter(|&t| families::count(sim, t) > 0).collect()
}

/// The family points a purchase adds. A crate's item is unknown.
fn family_gain(offer: &Offer) -> Vec<(Tag, u32)> {
    match offer {
        Offer::Item(i) => ITEMS[*i as usize].tags.iter().map(|&t| (t, 1)).collect(),
        Offer::Relic(key) => families::relic_family(key).map(|t| (t, families::RELIC_POINTS)).into_iter().collect(),
        Offer::Upgrade(key) => mutation_def(key)
            .filter(|m| TAGS.contains(&m.tag))
            .map(|m| (m.tag, 1))
            .into_iter()
            .collect(),
        _ => Vec::new(),
    }
}

/// What buying `offer` reaches: set bonuses and the doctrine.
fn reaches(sim: &SimState, offer: &Offer) -> Vec<(Tag, String)> {
    let mut open = doctrine(sim).is_none();
    family_gain(offer)
        .into_iter()
        .filter_map(|(tag, add)| {
            let have = families::count(sim, tag);
            let text = reach_text(tag, have, have + add, open)?;
            open &= have + add < DOCTRINE_AT;
            Some((tag, text))
        })
        .collect()
}

fn tag_at(sim: &SimState, l: &Layout, x: f32, y: f32) -> Option<usize> {
    (0..owned_tags(sim).len()).find(|&k| l.tag(k).contains(x, y))
}

fn pct(v: f32) -> String {
    format!("{:.0}%", v * 100.0)
}

/// Every number a purchase can move, as (name, value, shown, higher is better).
fn readings(sim: &SimState) -> Vec<(&'static str, f32, String, bool)> {
    let s = sim.stat_sheet();
    let v = |stat| sim.items.stats.value(stat);
    let mult = |name, stat| (name, v(stat), pct(v(stat)), true);
    vec![
        ("Damage", s.hit_damage, format!("{:.1}", s.hit_damage), true),
        ("Shots/s", s.shots_per_second, format!("{:.2}", s.shots_per_second), true),
        ("Gun DPS", s.gun_dps, format!("{:.0}", s.gun_dps), true),
        ("Crit chance", s.crit_chance, pct(s.crit_chance), true),
        ("Crit damage", s.crit_mult, format!("x{:.2}", s.crit_mult), true),
        ("Max hull", s.max_hull as f32, s.max_hull.to_string(), true),
        ("Hull", sim.player.hp as f32, sim.player.hp.to_string(), true),
        ("Speed", s.speed, format!("{:.0}", s.speed), true),
        ("Dash wait", s.dash_seconds, format!("{:.2}s", s.dash_seconds), false),
        ("Damage taken", v(Stat::Armour), pct(v(Stat::Armour)), false),
        ("Shield/wave", v(Stat::WaveShield), format!("{:.0}", v(Stat::WaveShield)), true),
        ("Pickup reach", v(Stat::PickupReach), format!("{:+.0}", v(Stat::PickupReach)), true),
        mult("Power-up time", Stat::PowerupTime),
        mult("Drops", Stat::PowerupDrop),
        mult("XP", Stat::Xp),
        mult("Scrap", Stat::ScrapGain),
        mult("Luck", Stat::Luck),
        mult("Ultra charge", Stat::UltraCharge),
        mult("Boss damage", Stat::BossDamage),
        mult("Elite damage", Stat::EliteDamage),
        mult("Blast size", Stat::BlastSize),
        mult("Shot speed", Stat::ProjectileSpeed),
    ]
}

fn diff(before: &SimState, after: &SimState) -> Vec<(&'static str, String, String, bool)> {
    readings(before)
        .into_iter()
        .zip(readings(after))
        .filter(|(a, b)| a.2 != b.2)
        .map(|(a, b)| (a.0, a.2, b.2, (b.1 > a.1) == a.3))
        .collect()
}

fn special_note(offer: &Offer) -> &'static str {
    match offer {
        Offer::Item(i) => ITEMS[*i as usize].text,
        Offer::Crate => "A random item. Luckier than the shelf.",
        Offer::Surges(_) => "Lasts from the start of the next wave.",
        _ => "",
    }
}

/// Effect lines of a card, with their colours.
fn card_lines(sim: &SimState, offer: &Offer) -> Vec<(String, [u8; 3])> {
    match offer {
        Offer::Item(i) => {
            let def = &ITEMS[*i as usize];
            let mut out: Vec<_> = def
                .mods
                .iter()
                .map(|&(stat, v)| (stat.line(v), if v >= 0.0 { GOOD } else { BAD }))
                .collect();
            if !def.text.is_empty() {
                out.push((def.text.to_string(), TEXT));
            }
            out
        }
        Offer::Mark(key) => {
            let mark = sim.player.weapon_mastery.get(key).copied().unwrap_or(1);
            vec![
                (format!("Mark {mark} > {}", mark + 1), TEXT),
                (format!("+{:.0}% damage with this gun", crate::sim::power::MASTERY_DAMAGE * 100.0), GOOD),
            ]
        }
        Offer::Upgrade(key) => {
            let lv = sim.mutations.stacks_of(key);
            vec![
                (format!("Level {lv} > {}", lv + 1), TEXT),
                (level_effect(key, lv + 1), GOOD),
            ]
        }
        Offer::Repair => {
            let share = shop::REPAIR_FRAC * sim.sector.rules.heal_mult;
            vec![(format!("Heal {:.0}% of your hull", share * 100.0), GOOD)]
        }
        Offer::Reinforce => vec![(format!("+{} max hull", shop::REINFORCE_HULL), GOOD)],
        Offer::Relic(key) => PERM_REWARD_POOL
            .iter()
            .filter(|r| r.key == *key)
            .map(|r| (r.desc.to_string(), TEXT))
            .collect(),
        Offer::Surges(pack) => {
            let name = |k: u8| ["Damage", "Fire", "Speed"][k as usize % 3];
            vec![(format!("{} Surge and {} Surge next wave", name(pack[0]), name(pack[1])), GOOD)]
        }
        Offer::Crate => vec![("A random item".to_string(), TEXT)],
    }
}

/// Kind shown under the name.
fn card_kind(offer: &Offer) -> (String, [u8; 3]) {
    let tier = shop::offer_tier(offer);
    let color = TIER_COLORS[tier as usize - 1];
    match offer {
        Offer::Item(i) if ITEMS[*i as usize].cursed => ("CURSED".to_string(), CURSE),
        Offer::Item(_) => (format!("TIER {}", ["I", "II", "III", "IV"][tier as usize - 1]), color),
        Offer::Mark(_) => ("WEAPON".to_string(), color),
        Offer::Upgrade(_) => ("MUTATION".to_string(), color),
        Offer::Repair | Offer::Reinforce => ("REPAIR".to_string(), color),
        Offer::Relic(_) => ("RELIC".to_string(), color),
        Offer::Surges(_) => ("BUNDLE".to_string(), color),
        Offer::Crate => ("CRATE".to_string(), color),
    }
}

impl ShopScreen {
    pub fn new() -> Self {
        Self {
            input_device: InputDevice::default(),
            focus: Focus::Card(0),
            sell_armed: None,
            said: Say::Arrive,
            picked: 0,
            page: 0,
            t: 0.0,
            say: "",
            say_t: 0.0,
            say_n: 0,
            reduce_motion: false,
            pointer: [0.0; 2],
            has_pointer: false,
            preview: Preview::default(),
            preview_key: String::new(),
        }
    }

    pub fn open(&mut self, sim: &SimState) {
        self.focus = Focus::Card(0);
        self.picked = 0;
        self.sell_armed = None;
        self.page = 0;
        self.t = 0.0;
        self.has_pointer = false;
        self.preview_key.clear();
        self.say_n = sim.shop.visits as usize;
        self.speak(Say::Arrive);
    }

    pub fn speak(&mut self, say: Say) {
        let list = lines(say);
        self.say = list[self.say_n % list.len()];
        self.say_n += 1;
        self.said = say;
        self.say_t = SAY_S;
    }

    fn armed(&self) -> bool {
        self.t >= ARM_S
    }

    pub fn update(&mut self, sim: &SimState, dt: f32, reduce_motion: bool) {
        self.t += dt;
        self.say_t = (self.say_t - dt).max(0.0);
        self.reduce_motion = reduce_motion;
        let owned = sim.items.owned.len();
        self.picked = self.picked.min(owned.saturating_sub(1));
        self.page = self.page.min(owned.saturating_sub(1) / CHIPS_SHOWN);
        match self.focus {
            Focus::Item(k) if k >= owned => {
                self.focus = if owned == 0 { Focus::Card(0) } else { Focus::Item(owned - 1) };
            }
            Focus::Item(k) => {
                self.picked = k;
                self.page = k / CHIPS_SHOWN;
            }
            Focus::SellButton if owned == 0 => self.focus = Focus::Card(0),
            Focus::Tag(k) if k >= owned_tags(sim).len() => self.focus = Focus::Card(0),
            _ => {}
        }
        let held = sim.items.owned.get(self.picked).map(|&(idx, _)| idx);
        if self.focus != Focus::SellButton || self.sell_armed.is_some_and(|(i, _)| Some(i) != held) {
            self.sell_armed = None;
        }
        self.refresh_preview(sim);
    }

    fn refresh_preview(&mut self, sim: &SimState) {
        let selling = matches!(self.focus, Focus::Item(_) | Focus::SellButton);
        let slot = match self.focus {
            Focus::Card(i) | Focus::Lock(i) => Some(i),
            _ => None,
        };
        let key = format!(
            "{:?}{}{:?}{:?}{}",
            self.focus, self.picked, sim.items.owned, sim.shop.slots, sim.items.scrap
        );
        if key == self.preview_key {
            return;
        }
        self.preview_key = key;
        let mut out = Preview::default();
        if selling {
            if let Some(&(idx, _)) = sim.items.owned.get(self.picked) {
                let mut after = sim.clone();
                crate::sim::items::change_stacks(&mut after, idx, false);
                out.title = format!("Sell one {}", ITEMS[idx as usize].name);
                out.note = ITEMS[idx as usize].text.to_string();
                out.rows = diff(sim, &after);
            }
        } else if let Some(s) = slot.and_then(|i| sim.shop.slots.get(i)) {
            out.title = shop::offer_name(&s.offer);
            out.note = special_note(&s.offer).to_string();
            if s.sold {
                out.note = "Sold.".to_string();
            } else if !matches!(s.offer, Offer::Crate | Offer::Surges(_)) {
                // Buy it on a copy of the run, so the numbers shown are the real ones.
                let mut after = sim.clone();
                after.items.scrap = i32::MAX / 2;
                if slot.and_then(|i| shop::buy(&mut after, i)).is_none() {
                    out.note = "You cannot carry another one.".to_string();
                } else {
                    let got: Vec<String> = reaches(sim, &s.offer).into_iter().map(|r| r.1).collect();
                    if !got.is_empty() {
                        out.reach = true;
                        out.note = got.join("  ·  ");
                    }
                }
                families::refresh(&mut after);
                out.rows = diff(sim, &after);
            }
        }
        self.preview = out;
    }

    pub fn on_mouse_move(&mut self, sim: &SimState, x: f32, y: f32, view_w: u32, view_h: u32) {
        self.pointer = [x, y];
        self.has_pointer = true;
        let l = Layout::new(view_w, view_h);
        if let Some(i) = (0..SLOTS).find(|&i| l.card(i).contains(x, y)) {
            self.focus = Focus::Card(i);
        } else if let Some(i) = (0..SLOTS).find(|&i| l.lock(i).contains(x, y)) {
            self.focus = Focus::Lock(i);
        } else if l.reroll().contains(x, y) {
            self.focus = Focus::Reroll;
        } else if l.leave().contains(x, y) {
            self.focus = Focus::Leave;
        } else if let Some(k) = self.chip_at(sim, &l, x, y) {
            self.focus = Focus::Item(k);
        } else if let Some(k) = tag_at(sim, &l, x, y) {
            self.focus = Focus::Tag(k);
        }
    }

    fn chip_at(&self, sim: &SimState, l: &Layout, x: f32, y: f32) -> Option<usize> {
        (0..CHIPS_SHOWN)
            .find(|&c| l.chip(c).contains(x, y))
            .map(|c| self.page * CHIPS_SHOWN + c)
            .filter(|&k| k < sim.items.owned.len())
    }

    pub fn on_mouse_press(&mut self, sim: &SimState, x: f32, y: f32, view_w: u32, view_h: u32) -> ShopAction {
        if !self.armed() {
            return ShopAction::None;
        }
        let l = Layout::new(view_w, view_h);
        let selling = matches!(self.focus, Focus::Item(_) | Focus::SellButton);
        if selling && l.sell().contains(x, y) {
            self.focus = Focus::SellButton;
            return self.activate(sim);
        }
        for i in 0..SLOTS {
            if l.price(i).contains(x, y) {
                self.focus = Focus::Card(i);
                return self.activate(sim);
            }
            if l.card(i).contains(x, y) {
                self.focus = Focus::Card(i);
                return ShopAction::None;
            }
            if l.lock(i).contains(x, y) {
                self.focus = Focus::Lock(i);
                return self.activate(sim);
            }
        }
        if l.reroll().contains(x, y) {
            self.focus = Focus::Reroll;
            return self.activate(sim);
        }
        if l.leave().contains(x, y) {
            return ShopAction::Leave;
        }
        if let Some(k) = tag_at(sim, &l, x, y) {
            self.focus = Focus::Tag(k);
            return ShopAction::None;
        }
        let pages = sim.items.owned.len().div_ceil(CHIPS_SHOWN);
        if pages > 1 && (l.prev_page().contains(x, y) || l.next_page().contains(x, y)) {
            let step = if l.next_page().contains(x, y) { 1 } else { pages - 1 };
            let page = (self.page + step) % pages;
            self.focus = Focus::Item(page * CHIPS_SHOWN);
            self.page = page;
        } else if let Some(k) = self.chip_at(sim, &l, x, y) {
            self.focus = Focus::Item(k);
            self.picked = k;
        }
        ShopAction::None
    }

    /// Enter on the focused control.
    fn activate(&mut self, sim: &SimState) -> ShopAction {
        match self.focus {
            Focus::Card(i) => {
                if shop::can_buy(sim, i) {
                    return ShopAction::Buy(i as u8);
                }
                if sim.shop.slots.get(i).is_some_and(|s| !s.sold && s.price > sim.items.scrap) {
                    self.speak(Say::TooDear);
                }
                ShopAction::None
            }
            Focus::Lock(i) => ShopAction::Lock(i as u8),
            Focus::Item(k) => {
                self.picked = k;
                self.focus = Focus::SellButton;
                ShopAction::None
            }
            Focus::SellButton => {
                let Some(&(idx, _)) = sim.items.owned.get(self.picked) else {
                    return ShopAction::None;
                };
                match self.sell_armed {
                    Some((held, at)) if held == idx => {
                        if self.t - at < SELL_CONFIRM_S {
                            return ShopAction::None;
                        }
                        self.sell_armed = None;
                        ShopAction::Sell(idx)
                    }
                    _ => {
                        self.sell_armed = Some((idx, self.t));
                        ShopAction::None
                    }
                }
            }
            Focus::Tag(_) => ShopAction::None,
            Focus::Reroll => {
                if shop::reroll_cost(sim) <= sim.items.scrap {
                    ShopAction::Reroll
                } else {
                    self.speak(Say::TooDear);
                    ShopAction::None
                }
            }
            Focus::Leave => ShopAction::Leave,
        }
    }

    /// `dx` and `dy` move the focus (y down), `slot` is a number key, `lock` and `back` are L and
    /// Escape.
    #[allow(clippy::too_many_arguments)]
    pub fn on_key(
        &mut self,
        sim: &SimState,
        dx: isize,
        dy: isize,
        confirm: bool,
        slot: Option<usize>,
        lock: bool,
        reroll: bool,
        back: bool,
    ) -> ShopAction {
        self.has_pointer = false;
        if dx != 0 || dy != 0 {
            self.move_focus(sim.items.owned.len(), owned_tags(sim).len(), dx, dy);
            return ShopAction::None;
        }
        if back {
            // The first press points at Leave, so a shop is never lost by accident.
            if self.focus == Focus::Leave && self.armed() {
                return ShopAction::Leave;
            }
            self.focus = Focus::Leave;
            return ShopAction::None;
        }
        if !self.armed() {
            return ShopAction::None;
        }
        if let Some(i) = slot.filter(|&i| i < SLOTS) {
            self.focus = Focus::Card(i);
            return self.activate(sim);
        }
        if lock {
            return match self.focus {
                Focus::Card(i) | Focus::Lock(i) => ShopAction::Lock(i as u8),
                _ => ShopAction::None,
            };
        }
        if reroll {
            let keep = self.focus;
            self.focus = Focus::Reroll;
            let action = self.activate(sim);
            self.focus = keep;
            return action;
        }
        if confirm {
            return self.activate(sim);
        }
        ShopAction::None
    }

    fn move_focus(&mut self, owned: usize, tags: usize, dx: isize, dy: isize) {
        let step = |i: usize, n: usize| (i as isize + dx).rem_euclid(n as isize) as usize;
        self.focus = match self.focus {
            Focus::Card(i) if dx != 0 => Focus::Card(step(i, SLOTS)),
            Focus::Card(i) if dy > 0 => Focus::Lock(i),
            Focus::Card(i) if dy < 0 && tags > 0 => Focus::Tag(i.min(tags - 1)),
            Focus::Card(i) => Focus::Card(i),
            Focus::Tag(k) if dx != 0 => Focus::Tag(step(k, tags.max(1))),
            Focus::Tag(k) if dy < 0 => Focus::Tag(k.saturating_sub(TAG_COLS * usize::from(k >= TAG_COLS))),
            Focus::Tag(k) if dy > 0 && k + TAG_COLS < tags => Focus::Tag(k + TAG_COLS),
            Focus::Tag(k) => Focus::Card(k % TAG_COLS + 3),
            Focus::Lock(i) if dx != 0 => Focus::Lock(step(i, SLOTS)),
            Focus::Lock(i) if dy < 0 => Focus::Card(i),
            Focus::Lock(i) => match i {
                _ if i < 4 && owned > 0 => Focus::Item(self.picked.min(owned - 1)),
                5 => Focus::Leave,
                _ => Focus::Reroll,
            },
            Focus::Item(k) if dx > 0 && k + 1 >= owned => Focus::Reroll,
            Focus::Item(k) if dx != 0 => Focus::Item((k as isize + dx).max(0) as usize),
            Focus::Item(_) if dy < 0 => Focus::SellButton,
            Focus::Item(k) => Focus::Item(k),
            Focus::SellButton if dy > 0 && owned > 0 => Focus::Item(self.picked),
            Focus::SellButton if dy != 0 || dx != 0 => Focus::Lock(5),
            Focus::SellButton => Focus::SellButton,
            Focus::Reroll if dx > 0 => Focus::Leave,
            Focus::Reroll if dx < 0 && owned > 0 => Focus::Item(owned - 1),
            Focus::Reroll if dy < 0 => Focus::Lock(4),
            Focus::Reroll => Focus::Reroll,
            Focus::Leave if dx < 0 => Focus::Reroll,
            Focus::Leave if dy < 0 => Focus::Lock(5),
            Focus::Leave => Focus::Leave,
        };
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        sim: &SimState,
        sdf: &mut SdfBatch,
        add: &mut SdfBatch,
        text: &mut TextBatch,
        fonts: &FontPack,
        view_w: u32,
        view_h: u32,
    ) {
        let l = Layout::new(view_w, view_h);
        let s = l.s;
        let time = if self.reduce_motion { 0.0 } else { self.t };
        sdf.panel(0.0, 0.0, view_w as f32, view_h as f32, 0.0, linear_rgba([6, 9, 17], 238, 1.0));
        self.draw_keeper(sim, sdf, add, text, fonts, &l, time);

        // Title, tags owned and the purse.
        let fit = |font, px: f32, str: &str, w: f32| fonts.fit_text(font, px, str, w * s);
        let title_px = l.px(20.0);
        text.draw(fit(FontId::Head, title_px, "SALVAGE STATION", 262.0), FontId::Head, title_px, l.x(590.0), l.y(13.0), AlignX::Left, AlignY::Center, GOLD, 255, true);
        let mut sub = format!("Wave {} cleared", shop::shop_wave(sim));
        let doctrine = doctrine(sim);
        if let Some(tag) = doctrine {
            sub = format!("{sub}  ·  DOCTRINE: {}", tag.doctrine().0);
        }
        let px = l.px(12.0);
        text.draw(fit(FontId::Regular, px, &sub, 265.0), FontId::Regular, px, l.x(590.0), l.y(32.0), AlignX::Left, AlignY::Center, doctrine.map_or(MUTED, Tag::color), 255, true);
        for (k, tag) in owned_tags(sim).into_iter().enumerate() {
            let n = families::count(sim, tag);
            let paid = n >= SET_AT[0];
            let r = l.tag(k);
            let on = self.focus == Focus::Tag(k);
            if on {
                sdf.panel_outline(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, 6.0 * s, 2.0, linear_rgba(TEXT, 230, 1.0));
            }
            let edge = if doctrine == Some(tag) { GOLD } else { tag.color() };
            draw_panel(sdf, r, 5.0 * s, if doctrine == Some(tag) { 2.0 } else { 1.0 }, mix_rgb(PANEL, tag.color(), if paid { 0.20 } else { 0.06 }), 245, edge, if paid { 190 } else { 90 }, 0.0);
            // How far the family is on its way to ten.
            let along = (n.min(DOCTRINE_AT) as f32 / DOCTRINE_AT as f32) * (r.w - 8.0 * s);
            sdf.panel(r.x + 4.0 * s, r.y + 1.5 * s, along, 2.0 * s, s, linear_rgba(edge, 235, 1.0));
            let label = format!("{} {n}", tag.label());
            let px = l.px(11.0);
            let (cx, cy) = r.center();
            text.draw(fonts.fit_text(FontId::Bold, px, &label, r.w - 4.0), FontId::Bold, px, cx, cy, AlignX::Center, AlignY::Center, tag.color(), if paid { 255 } else { 200 }, true);
        }
        let purse = l.rect(862.0, 8.0, 178.0, 70.0);
        draw_panel(sdf, purse, 10.0 * s, 1.6, PANEL, 235, SCRAP, 170, 3.0 * s);
        draw_item_icon(sdf, "scrap", l.x(890.0), l.y(43.0), 17.0 * s, SCRAP, 1.0);
        let scrap = sim.items.scrap.to_string();
        text.draw(fit(FontId::Head, l.px(28.0), &scrap, 112.0), FontId::Head, l.px(28.0), l.x(915.0), l.y(36.0), AlignX::Left, AlignY::Center, SCRAP, 255, true);
        text.draw("SCRAP", FontId::Bold, l.px(11.0), l.x(915.0), l.y(61.0), AlignX::Left, AlignY::Center, MUTED, 255, true);

        for i in 0..sim.shop.slots.len().min(SLOTS) {
            self.draw_card(sim, i, sdf, add, text, fonts, &l, time);
        }
        self.draw_preview(sim, sdf, text, fonts, &l);
        self.draw_owned(sim, sdf, text, &l);

        let cost = shop::reroll_cost(sim);
        let label = if cost == 0 { "Reroll  FREE".to_string() } else { format!("Reroll  {cost}") };
        self.button(sdf, text, fonts, &l, l.reroll(), &label, ACCENT, self.focus == Focus::Reroll, cost <= sim.items.scrap);
        self.button(sdf, text, fonts, &l, l.leave(), "Leave", GOOD, self.focus == Focus::Leave, true);
        let hint = match self.input_device {
            InputDevice::KeyboardMouse => "Click a price or press Enter: buy   L: lock   R: reroll   Esc: leave   Sell: pick an item, press Sell twice",
            InputDevice::Gamepad => "A: buy   X: lock   Y: reroll   B: leave   Sell: A on an item, then A twice on Sell",
            InputDevice::Touch => "Tap a price to buy.   Tap an item, then tap Sell twice.   Tap a family to see its bonuses.",
        };
        let px = l.px(12.0);
        text.draw(fonts.fit_text(FontId::Regular, px, hint, DW * s), FontId::Regular, px, l.x(DW * 0.5), l.y(551.0), AlignX::Center, AlignY::Center, MUTED, 235, true);
    }

    #[allow(clippy::too_many_arguments)]
    fn button(
        &self,
        sdf: &mut SdfBatch,
        text: &mut TextBatch,
        fonts: &FontPack,
        l: &Layout,
        r: UiRect,
        label: &str,
        color: [u8; 3],
        focused: bool,
        enabled: bool,
    ) {
        let color = if enabled { color } else { [110, 118, 132] };
        let fill = mix_rgb(PANEL, color, if focused { 0.42 } else { 0.18 });
        if focused {
            sdf.panel_outline(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0, 10.0 * l.s, 2.2, linear_rgba(TEXT, 230, 1.0));
        }
        draw_panel(sdf, r, 8.0 * l.s, 1.6, fill, 242, color, if enabled { 220 } else { 110 }, 2.0 * l.s);
        let px = l.px(16.0);
        let (cx, cy) = r.center();
        text.draw(fonts.fit_text(FontId::Bold, px, label, r.w - 8.0), FontId::Bold, px, cx, cy, AlignX::Center, AlignY::Center, if enabled { TEXT } else { MUTED }, if enabled { 255 } else { 160 }, true);
    }

    /// The counter and the robot behind it, with what it is saying.
    #[allow(clippy::too_many_arguments)]
    fn draw_keeper(
        &self,
        sim: &SimState,
        sdf: &mut SdfBatch,
        add: &mut SdfBatch,
        text: &mut TextBatch,
        fonts: &FontPack,
        l: &Layout,
        time: f32,
    ) {
        let s = l.s;
        let window = l.rect(0.0, 0.0, 572.0, 82.0);
        draw_panel(sdf, window, 12.0 * s, 1.6, [13, 21, 40], 250, [90, 126, 170], 150, 3.0 * s);
        // Stars through the station window.
        for i in 0..22 {
            let (x, y) = ((i * 97 % 560) as f32 + 6.0, (i * 53 % 58) as f32 + 6.0);
            let twinkle = 0.55 + 0.45 * (time * 1.3 + i as f32).sin();
            add.glow(l.x(x), l.y(y), 2.6 * s, 1.5, linear_rgba([190, 215, 255], (150.0 * twinkle) as u8, 1.0));
        }
        let cursed = self.say_t > 0.0 && lines(Say::Cursed).contains(&self.say);
        let bob = (time * 2.0).sin() * 1.6;
        let nod = if self.say_t > SAY_S - 0.5 && !self.reduce_motion { (self.say_t * 22.0).sin() * 2.0 } else { 0.0 };
        let metal = [116, 136, 160];
        let lit = [178, 198, 218];
        let shade = [62, 76, 98];
        let body = |sdf: &mut SdfBatch, x: f32, y: f32, w: f32, h: f32, r: f32, c: [u8; 3]| {
            let q = l.rect(x, y, w, h);
            sdf.panel(q.x, q.y, q.w, q.h, r * s, linear_rgba(c, 255, 1.0));
        };
        // Shoulders, arms, neck and head.
        body(sdf, 30.0, 52.0 + bob * 0.4, 56.0, 24.0, 9.0, shade);
        body(sdf, 33.0, 50.0 + bob * 0.4, 50.0, 20.0, 8.0, metal);
        body(sdf, 14.0, 56.0 - nod, 14.0, 18.0, 6.0, metal);
        body(sdf, 88.0, 56.0 + nod, 14.0, 18.0, 6.0, metal);
        body(sdf, 51.0, 42.0 + bob, 14.0, 12.0, 2.0, shade);
        body(sdf, 32.0, 12.0 + bob + nod, 52.0, 36.0, 11.0, shade);
        body(sdf, 34.0, 13.0 + bob + nod, 48.0, 31.0, 10.0, metal);
        body(sdf, 38.0, 14.5 + bob + nod, 40.0, 6.0, 3.0, lit);
        body(sdf, 39.0, 23.0 + bob + nod, 38.0, 16.0, 7.0, [10, 18, 30]);
        body(sdf, 55.0, 4.0 + bob + nod, 6.0, 10.0, 2.0, shade);
        add.glow(l.x(58.0), l.y(5.0 + bob + nod), 8.0 * s, 1.4, linear_rgba(SCRAP, 230, 1.6));
        let eye = if cursed { CURSE } else { [120, 240, 255] };
        let blink = if !self.reduce_motion && time % 3.4 > 3.25 { 1.5 } else { 6.0 };
        for x in [45.0, 63.0] {
            let y = 31.0 - blink * 0.5 + bob + nod;
            body(sdf, x, y, 8.0, blink, 2.0, eye);
            add.glow(l.x(x + 4.0), l.y(31.0 + bob + nod), 9.0 * s, 1.7, linear_rgba(eye, 130, 1.3));
        }
        // Counter.
        body(sdf, 8.0, 70.0, 100.0, 12.0, 3.0, [92, 70, 52]);
        body(sdf, 8.0, 70.0, 100.0, 3.0, 1.5, [178, 140, 96]);

        let fresh = self.said != Say::Arrive && self.say_t > SAY_S - SAY_FIRST_S;
        let sets = self.focused_tags(sim);
        if !fresh && !sets.is_empty() {
            self.draw_sets(sim, &sets, sdf, text, fonts, l);
            return;
        }
        let bubble = l.rect(122.0, 14.0, 436.0, 54.0);
        draw_panel(sdf, bubble, 12.0 * s, 1.4, [26, 40, 66], 250, ACCENT, 130, 0.0);
        sdf.triangle([l.x(122.5), l.y(30.0)], [l.x(108.0), l.y(36.0)], [l.x(122.5), l.y(44.0)], linear_rgba([26, 40, 66], 250, 1.0));
        if let Some(tag) = doctrine(sim).filter(|_| self.say_t <= 0.0) {
            let rule = format!("{}: {}", tag.doctrine().0, tag.doctrine().1);
            let px = l.px(13.0);
            for (i, part) in fonts.wrap_lines(FontId::Regular, px, &rule, 412.0 * s).into_iter().take(2).enumerate() {
                text.draw(part, FontId::Regular, px, l.x(138.0), l.y(32.0 + 18.0 * i as f32), AlignX::Left, AlignY::Center, tag.color(), 255, true);
            }
            return;
        }
        let line = if self.say_t > 0.0 {
            self.say
        } else if sim.shop.slots.iter().all(|x| x.sold) {
            "Cleaned me out. Next reroll is free."
        } else {
            "Take your time."
        };
        let px = l.px(16.0);
        text.draw(fonts.fit_text(FontId::Regular, px, line, 412.0 * s), FontId::Regular, px, l.x(138.0), l.y(41.0), AlignX::Left, AlignY::Center, TEXT, 255, true);
    }

    /// The tags the set panel explains: those of the focused ware, item or tag.
    fn focused_tags(&self, sim: &SimState) -> Vec<Tag> {
        let of_item = |n: u8| ITEMS[n as usize].tags.to_vec();
        match self.focus {
            Focus::Card(i) | Focus::Lock(i) => sim
                .shop
                .slots
                .get(i)
                .filter(|s| !s.sold)
                .map_or_else(Vec::new, |s| family_gain(&s.offer).into_iter().map(|g| g.0).collect()),
            Focus::Item(k) => sim.items.owned.get(k).map_or_else(Vec::new, |o| of_item(o.0)),
            Focus::SellButton => sim.items.owned.get(self.picked).map_or_else(Vec::new, |o| of_item(o.0)),
            Focus::Tag(k) => owned_tags(sim).get(k).copied().into_iter().collect(),
            _ => Vec::new(),
        }
    }

    /// For each family, the bonus at 3, 6 and 9 points. Reached ones are lit, and the one that
    /// buying the focused ware would reach is gold. One family alone also shows its doctrine.
    #[allow(clippy::too_many_arguments)]
    fn draw_sets(
        &self,
        sim: &SimState,
        tags: &[Tag],
        sdf: &mut SdfBatch,
        text: &mut TextBatch,
        fonts: &FontPack,
        l: &Layout,
    ) {
        let s = l.s;
        let panel = l.rect(118.0, 4.0, 448.0, 74.0);
        draw_panel(sdf, panel, 10.0 * s, 1.4, [20, 32, 54], 252, ACCENT, 130, 0.0);
        let buying = match self.focus {
            Focus::Card(i) => sim.shop.slots.get(i).map_or_else(Vec::new, |s| family_gain(&s.offer)),
            _ => Vec::new(),
        };
        let top = if tags.len() > 1 { 15.0 } else { 17.0 };
        for (row, &tag) in tags.iter().take(2).enumerate() {
            let y = top + row as f32 * 36.0;
            let have = families::count(sim, tag);
            let after = have + buying.iter().filter(|g| g.0 == tag).map(|g| g.1).sum::<u32>();
            let head = if after > have {
                format!("{}: {have} points, {after} if you buy", tag.label())
            } else {
                format!("{}: {have} points", tag.label())
            };
            let px = l.px(12.0);
            text.draw(fonts.fit_text(FontId::Bold, px, &head, 424.0 * s), FontId::Bold, px, l.x(130.0), l.y(y), AlignX::Left, AlignY::Center, tag.color(), 255, true);
            let parts: Vec<(String, u32)> = SET_AT
                .iter()
                .enumerate()
                .map(|(i, &at)| (format!("{at}: {}", bonus_text(tag, i)), at))
                .collect();
            let gap = 14.0 * s;
            let mut px = l.px(12.0);
            let width = |px: f32| parts.iter().map(|p| fonts.measure(FontId::Bold, px, &p.0).0).sum::<f32>() + gap * 2.0;
            px *= (424.0 * s / width(px)).min(1.0);
            let mut x = l.x(130.0);
            for (label, at) in &parts {
                let lit = have >= *at;
                let next = !lit && after >= *at;
                let color = if next { GOLD } else if lit { GOOD } else { MUTED };
                let w = fonts.measure(FontId::Bold, px, label).0;
                text.draw(label.clone(), FontId::Bold, px, x, l.y(y + 17.0), AlignX::Left, AlignY::Center, color, if lit || next { 255 } else { 190 }, true);
                x += w + gap;
            }
            if tags.len() == 1 {
                let (name, rule) = tag.doctrine();
                let color = if doctrine(sim) == Some(tag) {
                    GOOD
                } else if doctrine(sim).is_none() && after >= DOCTRINE_AT {
                    GOLD
                } else {
                    MUTED
                };
                let line = format!("{DOCTRINE_AT}: {name}. {rule}");
                let px = l.px(11.0);
                for (i, part) in fonts.wrap_lines(FontId::Regular, px, &line, 424.0 * s).into_iter().take(2).enumerate() {
                    text.draw(part, FontId::Regular, px, l.x(130.0), l.y(y + 36.0 + 14.0 * i as f32), AlignX::Left, AlignY::Center, color, 255, true);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_card(
        &self,
        sim: &SimState,
        i: usize,
        sdf: &mut SdfBatch,
        add: &mut SdfBatch,
        text: &mut TextBatch,
        fonts: &FontPack,
        l: &Layout,
        time: f32,
    ) {
        let s = l.s;
        let slot = &sim.shop.slots[i];
        let offer = &slot.offer;
        let r = l.card(i);
        let cx_d = i as f32 * CARD_STEP + CARD_W * 0.5;
        let cx = l.x(cx_d);
        let (kind, color) = card_kind(offer);
        let focused = self.focus == Focus::Card(i);
        let fill = mix_rgb(PANEL, color, if focused { 0.20 } else { 0.08 });
        if focused {
            sdf.panel_outline(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0, 12.0 * s, 2.4, linear_rgba(TEXT, 230, 1.0));
        }
        draw_panel(sdf, r, 10.0 * s, 1.8, fill, 248, color, if slot.sold { 60 } else { 190 }, 3.0 * s);
        sdf.panel(r.x + 8.0 * s, r.y + r.h - 7.0 * s, r.w - 16.0 * s, 4.0 * s, 2.0 * s, linear_rgba(color, 230, 1.0));
        if slot.sold {
            text.draw("SOLD", FontId::Head, l.px(24.0), cx, l.y(220.0), AlignX::Center, AlignY::Center, MUTED, 190, true);
            return;
        }
        // Icon on a lit plate.
        let iy = l.y(132.0);
        add.glow(cx, iy, 40.0 * s, 1.8, linear_rgba(color, 70, 1.2));
        match offer {
            Offer::Item(n) => draw_item_icon(sdf, ITEMS[*n as usize].key, cx, iy, 23.0 * s, if ITEMS[*n as usize].cursed { CURSE } else { ITEMS[*n as usize].tags[0].color() }, 1.0),
            Offer::Mark(key) => {
                draw_icon(IconId::from_weapon(key), cx, iy, 24.0 * s, color, 1.0, time, self.reduce_motion, sdf, add);
                draw_item_icon(sdf, "mark", cx + 26.0 * s, iy - 14.0 * s, 9.0 * s, GOOD, 1.0);
            }
            Offer::Upgrade(key) => {
                let accent = mutation_def(key).map_or(color, |m| m.accent);
                draw_mutation_icon(key, cx, iy, 25.0 * s, accent, time, self.reduce_motion, sdf, add);
            }
            Offer::Relic(key) => {
                if let Some(id) = IconId::from_reward_key(key) {
                    draw_icon(id, cx, iy, 24.0 * s, color, 1.0, time, self.reduce_motion, sdf, add);
                }
            }
            Offer::Repair => draw_item_icon(sdf, "repair", cx, iy, 23.0 * s, GOOD, 1.0),
            Offer::Reinforce => draw_item_icon(sdf, "reinforce", cx, iy, 23.0 * s, [160, 210, 130], 1.0),
            Offer::Surges(_) => draw_item_icon(sdf, "surges", cx, iy, 23.0 * s, [255, 190, 100], 1.0),
            Offer::Crate => draw_item_icon(sdf, "crate", cx, iy, 21.0 * s, [200, 160, 110], 1.0),
        }
        let room = (CARD_W - 14.0) * s;
        // Name: one line, or two when it is long.
        let name = shop::offer_name(offer);
        let name_px = l.px(15.0);
        let mut name_lines = fonts.wrap_lines(FontId::Bold, name_px, &name, room);
        name_lines.truncate(2);
        let mut y = if name_lines.len() > 1 { 165.0 } else { 173.0 };
        for line in &name_lines {
            text.draw(fonts.fit_text(FontId::Bold, name_px, line, room), FontId::Bold, name_px, cx, l.y(y), AlignX::Center, AlignY::Center, TEXT, 255, true);
            y += 16.0;
        }
        // A ware that cannot be carried again feeds nothing.
        let maxed = !shop::can_buy(sim, i) && slot.price <= sim.items.scrap;
        let gains = if maxed { Vec::new() } else { family_gain(offer) };
        let meta = kind;
        let px = l.px(10.5);
        text.draw(fonts.fit_text(FontId::Bold, px, &meta, room), FontId::Bold, px, cx, l.y(197.0), AlignX::Center, AlignY::Center, color, 255, true);
        // The families the ware feeds: points now and after buying it.
        let rows = gains.len().min(2);
        let mut open = doctrine(sim).is_none();
        for (n, &(tag, add)) in gains.iter().take(2).enumerate() {
            let have = families::count(sim, tag);
            let after = have + add;
            let word = if open && have < DOCTRINE_AT && after >= DOCTRINE_AT {
                open = false;
                Some("DOCTRINE!")
            } else {
                (!crate::ui::families::steps_crossed(have, after).is_empty()).then_some("BONUS!")
            };
            let mut line = format!("{} {have} > {after}", tag.label());
            if let Some(word) = word {
                line = format!("{line}  {word}");
            }
            let y = 318.0 - (rows - 1 - n) as f32 * 14.0;
            let px = l.px(11.0);
            text.draw(fonts.fit_text(FontId::Bold, px, &line, room), FontId::Bold, px, cx, l.y(y), AlignX::Center, AlignY::Center, if word.is_some() { GOLD } else { tag.color() }, 255, true);
        }
        let bottom = if rows == 0 { 328.0 } else { 318.0 - rows as f32 * 14.0 + 4.0 };
        // Effect lines, wrapped, shrinking when there is a lot to say.
        let effects = card_lines(sim, offer);
        let mut px = l.px(13.0);
        let mut wrapped: Vec<(String, [u8; 3])> = Vec::new();
        let mut step = 17.0;
        for _ in 0..3 {
            wrapped = effects
                .iter()
                .flat_map(|(t, c)| fonts.wrap_lines(FontId::Regular, px, t, room).into_iter().map(|w| (w, *c)))
                .collect();
            step = (px / s * 1.2).max(13.0);
            if 214.0 + step * wrapped.len() as f32 <= bottom {
                break;
            }
            px = (px * 0.9).max(8.0 * ui_density());
        }
        for (n, (line, col)) in wrapped.iter().enumerate() {
            let y = 217.0 + step * n as f32;
            if y > bottom - 4.0 {
                break;
            }
            text.draw(line.clone(), FontId::Regular, px, cx, l.y(y), AlignX::Center, AlignY::Center, *col, 255, true);
        }
        // Price: dim but always shown.
        let can = shop::can_buy(sim, i);
        let p = l.price(i);
        let tone = if can { SCRAP } else { [104, 110, 122] };
        draw_panel(sdf, p, 8.0 * s, 1.4, mix_rgb(PANEL, tone, if can { 0.28 } else { 0.08 }), 250, tone, if can { 230 } else { 90 }, 0.0);
        let price = slot.price.to_string();
        let px = l.px(19.0);
        let w = fonts.measure(FontId::Head, px, &price).0;
        let (pcx, pcy) = p.center();
        // Why it cannot be bought, beside the price.
        let why = if can {
            None
        } else if slot.price > sim.items.scrap {
            Some(format!("need {}", slot.price - sim.items.scrap))
        } else {
            Some("maxed".to_string())
        };
        let small = l.px(11.0);
        let side = why.as_ref().map_or(0.0, |t| fonts.measure(FontId::Bold, small, t).0 + 8.0 * s);
        let left = pcx - (18.0 * s + w + side) * 0.5;
        draw_item_icon(sdf, "scrap", left + 8.0 * s, pcy, 9.0 * s, tone, if can { 1.0 } else { 0.6 });
        text.draw(price, FontId::Head, px, left + 18.0 * s, pcy, AlignX::Left, AlignY::Center, if can { TEXT } else { BAD }, 255, true);
        if let Some(why) = why {
            text.draw(why, FontId::Bold, small, left + 18.0 * s + w + 8.0 * s, pcy, AlignX::Left, AlignY::Center, BAD, 255, true);
        }
        if slot.locked {
            sdf.panel_outline(r.x, r.y, r.w, r.h, 10.0 * s, 2.6, linear_rgba(GOLD, 235, 1.0));
            draw_item_icon(sdf, "lock", r.x + 15.0 * s, r.y + r.h - 15.0 * s, 8.0 * s, GOLD, 1.0);
        }

        let lr = l.lock(i);
        let on = slot.locked;
        let label = if on { "Locked" } else { "Lock" };
        self.button(sdf, text, fonts, l, lr, label, if on { GOLD } else { [120, 140, 170] }, self.focus == Focus::Lock(i), true);
        if on {
            draw_item_icon(sdf, "lock", lr.x + 18.0 * s, lr.center().1, 8.0 * s, GOLD, 1.0);
        }
    }

    fn draw_preview(&self, sim: &SimState, sdf: &mut SdfBatch, text: &mut TextBatch, fonts: &FontPack, l: &Layout) {
        let s = l.s;
        let r = l.rect(0.0, 422.0, DW, 54.0);
        draw_panel(sdf, r, 9.0 * s, 1.2, PANEL, 240, [90, 126, 170], 120, 0.0);
        let selling = matches!(self.focus, Focus::Item(_) | Focus::SellButton) && !sim.items.owned.is_empty();
        let right = if selling { 878.0 } else { DW - 12.0 };
        let p = &self.preview;
        if p.title.is_empty() {
            text.draw("Pick something to see what it changes.", FontId::Regular, l.px(14.0), l.x(14.0), l.y(449.0), AlignX::Left, AlignY::Center, MUTED, 255, true);
        } else {
            let px = l.px(14.0);
            text.draw(fonts.fit_text(FontId::Bold, px, &p.title, 196.0 * s), FontId::Bold, px, l.x(14.0), l.y(437.0), AlignX::Left, AlignY::Center, GOLD, 255, true);
            let px_note = l.px(12.0);
            text.draw(fonts.fit_text(FontId::Regular, px_note, &p.note, 196.0 * s), FontId::Regular, px_note, l.x(14.0), l.y(461.0), AlignX::Left, AlignY::Center, if p.reach { GOLD } else { MUTED }, 255, true);
            // Changes in a grid: as many columns as fit, two rows.
            let col_w = 210.0;
            let cols = ((right - 222.0) / col_w).floor().max(1.0) as usize;
            for (n, (name, a, b, better)) in p.rows.iter().take(cols * 2).enumerate() {
                let x = 222.0 + (n % cols) as f32 * col_w;
                let y = if p.rows.len() <= cols { 449.0 } else { 437.0 + (n / cols) as f32 * 24.0 };
                let px = l.px(13.0);
                let name_text = fonts.fit_text(FontId::Regular, px, name, 92.0 * s);
                text.draw(name_text, FontId::Regular, px, l.x(x), l.y(y), AlignX::Left, AlignY::Center, TEXT, 255, true);
                let value = fonts.fit_text(FontId::Bold, px, &format!("{a} > {b}"), 110.0 * s);
                text.draw(value, FontId::Bold, px, l.x(x + 94.0), l.y(y), AlignX::Left, AlignY::Center, if *better { GOOD } else { BAD }, 255, true);
            }
        }
        if selling {
            if let Some(&(idx, _)) = sim.items.owned.get(self.picked) {
                let value = shop::sell_value(sim, idx);
                let (label, color) = if self.sell_armed.is_some_and(|(i, _)| i == idx) {
                    (format!("Confirm  +{value}"), BAD)
                } else {
                    (format!("Sell  +{value}"), SCRAP)
                };
                self.button(sdf, text, fonts, l, l.sell(), &label, color, self.focus == Focus::SellButton, true);
            }
        }
    }

    fn draw_owned(&self, sim: &SimState, sdf: &mut SdfBatch, text: &mut TextBatch, l: &Layout) {
        let s = l.s;
        let owned = &sim.items.owned;
        let head = if owned.is_empty() {
            "YOUR ITEMS: none yet".to_string()
        } else {
            format!("YOUR ITEMS (selling pays {:.0}%)", sim.items.sell_frac() * 100.0)
        };
        text.draw(head, FontId::Bold, l.px(11.0), l.x(2.0), l.y(485.0), AlignX::Left, AlignY::Center, MUTED, 255, true);
        for (c, &(idx, n)) in owned.iter().skip(self.page * CHIPS_SHOWN).take(CHIPS_SHOWN).enumerate() {
            let k = self.page * CHIPS_SHOWN + c;
            let def = &ITEMS[idx as usize];
            let r = l.chip(c);
            let tier = if def.cursed { CURSE } else { TIER_COLORS[def.tier as usize - 1] };
            let focused = self.focus == Focus::Item(k) || (self.focus == Focus::SellButton && self.picked == k);
            if focused {
                sdf.panel_outline(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, 8.0 * s, 2.0, linear_rgba(TEXT, 230, 1.0));
            }
            draw_panel(sdf, r, 7.0 * s, 1.2, mix_rgb(PANEL, tier, 0.12), 250, tier, 180, 0.0);
            let (cx, cy) = r.center();
            draw_item_icon(sdf, def.key, cx, cy, 15.0 * s, if def.cursed { CURSE } else { def.tags[0].color() }, 1.0);
            if n > 1 {
                text.draw(format!("x{n}"), FontId::Bold, l.px(11.0), r.x + r.w - 2.0 * s, r.y + 8.0 * s, AlignX::Right, AlignY::Center, TEXT, 255, true);
            }
        }
        if owned.len() > CHIPS_SHOWN {
            for (r, glyph) in [(l.prev_page(), "<"), (l.next_page(), ">")] {
                let (cx, cy) = r.center();
                text.draw(glyph, FontId::Head, l.px(20.0), cx, cy, AlignX::Center, AlignY::Center, ACCENT, 255, true);
            }
        }
    }
}
