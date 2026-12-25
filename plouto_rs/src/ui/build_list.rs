//! The BUILD list of the pause screen: everything the run has picked up, grouped under small
//! headings, each entry with what it does. It scrolls when it does not fit.

use crate::render::sdf::{linear_rgba, SdfBatch};
use crate::render::text::{AlignX, AlignY, FontId, FontPack, TextBatch};
use crate::sim::items::ITEMS;
use crate::sim::mutations::{level_effect, max_stacks, CORES, EVOLUTIONS, MUTATIONS};
use crate::sim::rpg::{reward_category, PERM_REWARD_POOL};
use crate::sim::state::SimState;
use crate::sim::families::{count, POWER_PER_POINT, SET_AT};
use crate::sim::items::TAGS;
use crate::ui::families;
use crate::ui::theme::{UiRect, ACCENT, GOLD, MUTED, TEXT};

const SCRAP: [u8; 3] = [255, 196, 92];
const HEADING_H: f32 = 20.0;

/// One line of the list: a group heading, or something the player owns.
#[derive(Debug, Clone)]
pub struct BuildRow {
    pub heading: bool,
    pub name: &'static str,
    pub level: String,
    pub effect: String,
    pub accent: [u8; 3],
}

/// Where the list sits on the status panel, in design units from its top left corner.
#[derive(Debug, Clone, Copy)]
pub struct ListView {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Narrow columns put the effect under the name.
    pub two_lines: bool,
}

impl ListView {
    /// The list on a status panel `width` by `height` design units.
    pub fn of(compact: bool, width: f32, height: f32) -> Self {
        if compact {
            Self { x: 18.0, y: 72.0, w: width - 36.0, h: height - 82.0, two_lines: false }
        } else {
            Self { x: 312.0, y: 82.0, w: width - 330.0, h: height - 94.0, two_lines: true }
        }
    }

    fn height_of(&self, row: &BuildRow) -> f32 {
        match (row.heading, self.two_lines) {
            (true, _) => HEADING_H,
            (false, true) => 33.0,
            (false, false) => 21.0,
        }
    }

    /// The scroll buttons, up then down, above the list's right end.
    pub fn buttons(&self, panel: UiRect, s: f32) -> [UiRect; 2] {
        let y = panel.y + panel.h - (self.y - 4.0) * s;
        let right = panel.x + (self.x + self.w) * s;
        [
            UiRect::new(right - 74.0 * s, y, 34.0 * s, 24.0 * s),
            UiRect::new(right - 34.0 * s, y, 34.0 * s, 24.0 * s),
        ]
    }
}

/// Every row of the run's build.
pub fn rows(sim: &SimState) -> Vec<BuildRow> {
    let owned = &sim.mutations;
    let mut out = Vec::new();
    let mut group = |title: &'static str, list: Vec<BuildRow>| {
        if !list.is_empty() {
            out.push(BuildRow {
                heading: true,
                name: title,
                level: String::new(),
                effect: String::new(),
                accent: GOLD,
            });
            out.extend(list);
        }
    };
    let entry = |name, level: String, effect: String, accent| BuildRow {
        heading: false,
        name,
        level,
        effect,
        accent,
    };
    group(
        "EVOLUTIONS",
        EVOLUTIONS
            .iter()
            .filter(|e| owned.stacks_of(e.def.key) > 0)
            .map(|e| {
                let effect = evolution_effect(e.def.key, e.def.desc).to_string();
                entry(e.def.title, "EVO".to_string(), effect, GOLD)
            })
            .collect(),
    );
    for (title, defs) in [("MUTATIONS", MUTATIONS), ("CORES", CORES)] {
        group(
            title,
            defs.iter()
                .filter(|d| owned.stacks_of(d.key) > 0)
                .map(|d| {
                    let level = owned.stacks_of(d.key);
                    let shown = format!("{level}/{}", max_stacks(d.key));
                    entry(d.title, shown, level_effect(d.key, level), d.accent)
                })
                .collect(),
        );
    }
    group(
        "ITEMS",
        sim.items
            .owned
            .iter()
            .map(|&(idx, n)| {
                let def = &ITEMS[idx as usize];
                let mut parts: Vec<String> = def
                    .mods
                    .iter()
                    .map(|&(stat, v)| stat.line(v * f32::from(n)))
                    .collect();
                if !def.text.is_empty() {
                    parts.push(def.text.to_string());
                }
                entry(def.name, format!("x{n}"), parts.join(", "), SCRAP)
            })
            .collect(),
    );
    for (title, relics) in [("RELICS", true), ("BOSS UPGRADES", false)] {
        group(
            title,
            PERM_REWARD_POOL
                .iter()
                .filter(|r| (reward_category(r.key) == "RELIC") == relics)
                .filter_map(|r| {
                    let n = sim
                        .run_permanent_rewards
                        .iter()
                        .filter(|k| k.as_str() == r.key)
                        .count();
                    let level = if relics { String::new() } else { format!("x{n}") };
                    (n > 0).then(|| entry(r.title, level, r.desc.to_string(), [194, 132, 255]))
                })
                .collect(),
        );
    }
    out
}

/// The phone's FAMILIES block, listed above the build: points, power, reached bonuses and the
/// doctrine. Long text runs on into unnamed rows.
pub fn family_rows(sim: &SimState) -> Vec<BuildRow> {
    let row = |name, level: String, effect: String, accent| BuildRow { heading: false, name, level, effect, accent };
    let mut out = vec![BuildRow { heading: true, name: "FAMILIES  (points to 10)", level: String::new(), effect: String::new(), accent: MUTED }];
    let doctrine = families::doctrine(sim);
    let mut push = |name: &'static str, level: String, effect: String, accent| {
        for (i, line) in chunks(&effect, 68).into_iter().enumerate() {
            let (name, level) = if i == 0 { (name, level.clone()) } else { ("", String::new()) };
            out.push(row(name, level, line, accent));
        }
    };
    match doctrine {
        Some(tag) => push("DOCTRINE", String::new(), format!("{}: {}", tag.doctrine().0, tag.doctrine().1), tag.color()),
        None => push("DOCTRINE", String::new(), "None yet. The first family to 10 sets it.".to_string(), MUTED),
    }
    for tag in TAGS {
        let n = count(sim, tag);
        let bonus = families::reached(tag, n);
        let text = if bonus.is_empty() {
            format!("at {}: {}", SET_AT[0], families::bonus_text(tag, 0))
        } else {
            bonus.join(", ")
        };
        let power = 1.0 + POWER_PER_POINT * n as f32;
        let accent = if n > 0 { tag.color() } else { MUTED };
        push(tag.label(), n.to_string(), format!("x{power:.2}  ·  {text}"), accent);
    }
    out
}

/// Splits on spaces into lines of at most `max` characters.
fn chunks(text: &str, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match out.last_mut() {
            Some(line) if line.chars().count() + word.chars().count() < max => {
                line.push(' ');
                line.push_str(word);
            }
            _ => out.push(word.to_string()),
        }
    }
    out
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

/// The last row the list can start at and still be full.
pub fn max_scroll(rows: &[BuildRow], view: &ListView) -> usize {
    let mut used = 0.0;
    let fit = rows
        .iter()
        .rev()
        .take_while(|r| {
            used += view.height_of(r);
            used <= view.h
        })
        .count();
    rows.len() - fit
}

/// How many rows fit from `first` on.
fn shown(rows: &[BuildRow], view: &ListView, first: usize) -> usize {
    let mut used = 0.0;
    rows.iter()
        .skip(first)
        .take_while(|r| {
            used += view.height_of(r);
            used <= view.h
        })
        .count()
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    rows: &[BuildRow],
    view: &ListView,
    scroll: usize,
    panel: UiRect,
    s: f32,
    sdf: &mut SdfBatch,
    text: &mut TextBatch,
    fonts: &FontPack,
) {
    let top = panel.y + panel.h;
    let mut put = |value: &str, font, px: f32, x: f32, y: f32, align, color, max_w: f32| {
        text.draw(
            fonts.fit_text(font, px * s, value, max_w * s),
            font,
            px * s,
            panel.x + x * s,
            top - y * s,
            align,
            AlignY::Center,
            color,
            250,
            false,
        );
    };
    let head_y = view.y - 16.0;
    put("BUILD", FontId::Bold, 13.0, view.x, head_y, AlignX::Left, GOLD, 80.0);
    if rows.is_empty() {
        put("Nothing picked up yet.", FontId::Regular, 13.0, view.x, view.y + 12.0, AlignX::Left, MUTED, view.w);
        return;
    }
    let max = max_scroll(rows, view);
    let first = scroll.min(max);
    let count = shown(rows, view, first);
    let mut y = view.y;
    for row in rows.iter().skip(first).take(count) {
        let h = view.height_of(row);
        let mid = y + h * 0.5;
        if row.heading {
            put(row.name, FontId::Bold, 11.0, view.x, mid + 2.0, AlignX::Left, MUTED, view.w);
        } else if view.two_lines {
            put(row.name, FontId::Bold, 13.0, view.x, y + 9.0, AlignX::Left, row.accent, view.w - 50.0);
            put(&row.level, FontId::Bold, 12.5, view.x + view.w, y + 9.0, AlignX::Right, TEXT, 46.0);
            put(&row.effect, FontId::Regular, 12.0, view.x, y + 24.0, AlignX::Left, MUTED, view.w);
        } else {
            put(row.name, FontId::Bold, 13.0, view.x, mid, AlignX::Left, row.accent, 128.0);
            put(&row.level, FontId::Bold, 12.5, view.x + 170.0, mid, AlignX::Right, TEXT, 40.0);
            put(&row.effect, FontId::Regular, 12.0, view.x + 180.0, mid, AlignX::Left, MUTED, view.w - 180.0);
        }
        y += h;
    }
    if max == 0 {
        return;
    }
    let owned = |slice: &[BuildRow]| slice.iter().filter(|r| !r.heading && !r.name.is_empty()).count();
    let before = owned(&rows[..first]);
    let visible = owned(&rows[first..first + count]);
    let range = format!("{}-{} of {}", before + 1, before + visible, owned(rows));
    put(&range, FontId::Regular, 11.0, view.x + view.w - 82.0, head_y, AlignX::Right, MUTED, 90.0);
    for (i, r) in view.buttons(panel, s).into_iter().enumerate() {
        let live = if i == 0 { first > 0 } else { first < max };
        let color = if live { ACCENT } else { [80, 92, 112] };
        sdf.panel(r.x, r.y, r.w, r.h, 6.0 * s, linear_rgba([30, 48, 74], 245, 1.0));
        sdf.panel_outline(r.x, r.y, r.w, r.h, 6.0 * s, 1.4, linear_rgba(color, 220, 1.0));
        let (cx, cy) = r.center();
        let (tip, base) = if i == 0 { (5.0, -4.0) } else { (-5.0, 4.0) };
        sdf.triangle(
            [cx, cy + tip * s],
            [cx - 7.0 * s, cy + base * s],
            [cx + 7.0 * s, cy + base * s],
            linear_rgba(color, 255, 1.0),
        );
    }
}
