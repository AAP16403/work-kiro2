//! What the screens share about families: names, bonus wording, the ten-step point track and the
//! pause screen's FAMILIES column. Reads the sim, changes nothing.

use crate::render::sdf::{linear_rgba, mix_rgb, SdfBatch};
use crate::render::text::{AlignX, AlignY, FontId, FontPack, TextBatch};
use crate::sim::families::{self, DOCTRINE_AT, SET_AT};
use crate::sim::items::{Tag, TAGS};
use crate::sim::state::SimState;
use crate::ui::theme::{UiRect, GOLD, MUTED, TEXT};

/// The set bonus of step `step` in words.
pub fn bonus_text(tag: Tag, step: usize) -> String {
    let (stat, value) = tag.set_bonus()[step];
    stat.line(value)
}

/// The set bonuses `points` have paid, in order.
pub fn reached(tag: Tag, points: u32) -> Vec<String> {
    (0..SET_AT.len()).filter(|&i| points >= SET_AT[i]).map(|i| bonus_text(tag, i)).collect()
}

/// The doctrine in force, or the one the points already earn before the next step records it.
pub fn doctrine(sim: &SimState) -> Option<Tag> {
    sim.families.doctrine.or_else(|| {
        TAGS.into_iter()
            .map(|t| (t, families::count(sim, t)))
            .filter(|&(_, n)| n >= DOCTRINE_AT)
            .max_by_key(|&(t, n)| (n, std::cmp::Reverse(t as usize)))
            .map(|(t, _)| t)
    })
}

/// The bonus steps (indices into `SET_AT`) that going from `have` to `after` points pays.
pub fn steps_crossed(have: u32, after: u32) -> Vec<usize> {
    (0..SET_AT.len()).filter(|&i| have < SET_AT[i] && after >= SET_AT[i]).collect()
}

/// What a pick taking `tag` from `have` to `after` reaches, as "SWIFT 3: +15% Dash recharge".
/// `open` is true while the run has no doctrine.
pub fn reach_text(tag: Tag, have: u32, after: u32, open: bool) -> Option<String> {
    if open && have < DOCTRINE_AT && after >= DOCTRINE_AT {
        return Some(format!("DOCTRINE: {}", tag.doctrine().0));
    }
    let steps = steps_crossed(have, after);
    let last = *steps.last()?;
    let bonus: Vec<String> = steps.iter().map(|&i| bonus_text(tag, i)).collect();
    Some(format!("{} {}: {}", tag.label(), SET_AT[last], bonus.join(", ")))
}

/// The strongest family and its points, if any family has some.
pub fn top(sim: &SimState) -> Option<(Tag, u32)> {
    TAGS.into_iter()
        .map(|t| (t, families::count(sim, t)))
        .filter(|&(_, n)| n > 0)
        .max_by_key(|&(t, n)| (n, std::cmp::Reverse(t as usize)))
}

/// One line for the run report.
pub fn report_line(sim: &SimState) -> String {
    let first = doctrine(sim).map(|t| format!("DOCTRINE: {}", t.doctrine().0));
    let second = top(sim).map(|(t, n)| format!("TOP FAMILY: {} {n}", t.label()));
    [first, second].into_iter().flatten().collect::<Vec<_>>().join("  ·  ")
}

/// What a ship's family means, in one line.
pub fn ship_line(ship_id: &str) -> (String, [u8; 3]) {
    match families::ship_family(ship_id) {
        Some(tag) => (
            format!("{} family +{} points  ·  {} at {DOCTRINE_AT}", tag.label(), families::ship_points(ship_id, tag), tag.doctrine().0),
            tag.color(),
        ),
        None => (format!("All 6 families +{} point  ·  any doctrine", families::ship_points(ship_id, Tag::Gunner)), TEXT),
    }
}

/// Ten steps filling the box: gold marks the ones a pick adds, ticks mark 3, 6, 9 and 10.
pub fn draw_track(sdf: &mut SdfBatch, r: UiRect, have: u32, after: u32, color: [u8; 3], alpha: f32) {
    let gap = (r.w * 0.012).max(1.0);
    let step = (r.w - gap * 9.0) / 10.0;
    for i in 0..DOCTRINE_AT {
        let x = r.x + i as f32 * (step + gap);
        let at = i + 1;
        let mark = SET_AT.contains(&at) || at == DOCTRINE_AT;
        let fill = if at <= have {
            color
        } else if at <= after {
            GOLD
        } else if mark {
            mix_rgb([44, 55, 78], color, 0.30)
        } else {
            [40, 50, 72]
        };
        let a = (255.0 * alpha) as u8;
        sdf.panel(x, r.y, step, r.h, (r.h * 0.3).min(step * 0.5), linear_rgba(fill, a, 1.0));
        if mark {
            // A tick under each step that pays.
            let tick = (r.h * 0.34).max(1.5);
            let lit = if at <= after.max(have) { GOLD } else { [150, 164, 190] };
            sdf.panel(x + step * 0.2, r.y - tick * 1.7, step * 0.6, tick, tick * 0.4, linear_rgba(lit, a, 1.0));
        }
    }
}

/// The FAMILIES column of the pause screen, filling `area` (screen pixels) at scale `s`.
pub fn draw_column(sim: &SimState, area: UiRect, s: f32, sdf: &mut SdfBatch, text: &mut TextBatch, fonts: &FontPack) {
    let top = area.y + area.h;
    let mut put = |value: &str, font: FontId, px: f32, x: f32, y: f32, align: AlignX, color: [u8; 3]| {
        let room = if align == AlignX::Left { area.x + area.w - x } else { area.w };
        text.draw(fonts.fit_text(font, px * s, value, room), font, px * s, x, y, align, AlignY::Center, color, 250, false);
    };
    put("FAMILIES", FontId::Bold, 13.0, area.x, top - 7.0 * s, AlignX::Left, GOLD);
    let doctrine = doctrine(sim);
    let mut y = top - 28.0 * s;
    for tag in TAGS {
        let n = families::count(sim, tag);
        let tone = if n > 0 { tag.color() } else { MUTED };
        let power = 1.0 + families::POWER_PER_POINT * n as f32;
        let name = if doctrine == Some(tag) { format!("{}  {n}  DOCTRINE", tag.label()) } else { format!("{}  {n}", tag.label()) };
        put(&name, FontId::Bold, 12.5, area.x, y, AlignX::Left, tone);
        put(&format!("power x{power:.2}"), FontId::Regular, 11.0, area.x + area.w, y, AlignX::Right, TEXT);
        draw_track(sdf, UiRect::new(area.x, y - 17.0 * s, area.w, 6.0 * s), n, n, tag.color(), 1.0);
        let bonus = reached(tag, n);
        let lines = if bonus.is_empty() {
            vec![format!("At {}: {}", SET_AT[0], bonus_text(tag, 0))]
        } else {
            fonts.wrap_lines(FontId::Regular, 11.0 * s, &bonus.join(", "), area.w)
        };
        for (i, line) in lines.iter().take(2).enumerate() {
            let color = if bonus.is_empty() { MUTED } else { [150, 226, 176] };
            put(line, FontId::Regular, 11.0, area.x, y - (29.0 + i as f32 * 13.0) * s, AlignX::Left, color);
        }
        y -= 62.0 * s;
    }
    y += 2.0 * s;
    sdf.line(area.x, y + 8.0 * s, area.x + area.w, y + 8.0 * s, s, linear_rgba([80, 96, 124], 200, 1.0));
    let (title, rule, color) = match doctrine {
        Some(tag) => (format!("DOCTRINE: {}", tag.doctrine().0), tag.doctrine().1.to_string(), tag.color()),
        None => ("NO DOCTRINE YET".to_string(), format!("The first family to {DOCTRINE_AT} points sets it."), MUTED),
    };
    put(&title, FontId::Bold, 12.5, area.x, y - 6.0 * s, AlignX::Left, color);
    for (i, line) in fonts.wrap_lines(FontId::Regular, 11.0 * s, &rule, area.w).iter().take(4).enumerate() {
        put(line, FontId::Regular, 11.0, area.x, y - (21.0 + i as f32 * 13.0) * s, AlignX::Left, TEXT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pick_names_the_bonus_or_doctrine_it_reaches() {
        assert_eq!(reach_text(Tag::Swift, 0, 2, true), None);
        assert!(reach_text(Tag::Swift, 2, 3, true).unwrap().starts_with("SWIFT 3: "));
        assert!(reach_text(Tag::Swift, 2, 6, true).unwrap().starts_with("SWIFT 6: "));
        assert_eq!(reach_text(Tag::Swift, 9, 11, true).unwrap(), "DOCTRINE: Afterimage");
        assert_eq!(reach_text(Tag::Swift, 9, 11, false), None);
    }
}
