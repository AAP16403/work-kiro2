//! The stop between sectors: three sector cards, or an event's choices. Also the small route
//! readouts for the HUD and the pause screen.

use std::f32::consts::{SQRT_2, TAU};

use crate::input::glyphs::InputDevice;
use crate::render::sdf::{linear_rgba, mix_rgb, SdfBatch};
use crate::render::text::{AlignX, AlignY, FontId, FontPack, TextBatch};
use crate::sim::config::{ISO_SCALE_X, ISO_SCALE_Y, MAP_CROSS, MAP_DIAMOND, MAP_DONUT};
use crate::sim::intermission::Stop;
use crate::sim::sectors::{self, event_view, EventView, Offer};
use crate::sim::state::SimState;
use crate::ui::theme::{
    draw_panel, pt_px, ui_safe_rect, ui_scale, UiRect, ACCENT, GOLD, MUTED, PANEL, TEXT,
};

/// A held fire key or a mashed button cannot pick before this.
const ARM_S: f32 = 0.45;
const RULE: [u8; 3] = [255, 118, 82];
const REWARD: [u8; 3] = [110, 232, 150];
/// Sectors in a full run.
const ROUTE_SECTORS: u32 = 8;

fn shape_index(shape: &str) -> f32 {
    match shape {
        MAP_DONUT => 1.0,
        MAP_CROSS => 2.0,
        MAP_DIAMOND => 3.0,
        _ => 0.0,
    }
}

fn shape_name(shape: &str) -> &'static str {
    match shape {
        MAP_DONUT => "DONUT",
        MAP_CROSS => "CROSS",
        MAP_DIAMOND => "DIAMOND",
        _ => "CIRCLE",
    }
}

#[derive(Debug, Clone)]
enum View {
    Offers(Vec<Offer>),
    Event(EventView),
}

pub struct SectorScreen {
    pub input_device: InputDevice,
    view: View,
    /// Number (from 1) of the sector being picked, or of the one in progress for an event.
    number: u32,
    paid: String,
    status: String,
    pub focus: usize,
    t: f32,
    reduce_motion: bool,
    pointer: Option<[f32; 2]>,
    /// Star Charts: `?` sectors are shown.
    charts: bool,
}

impl Default for SectorScreen {
    fn default() -> Self {
        Self::new()
    }
}

struct Layout {
    s: f32,
    cx: f32,
    /// Top of the whole block; everything is measured down from here.
    top: f32,
    cards: Vec<UiRect>,
}

impl SectorScreen {
    pub fn new() -> Self {
        Self {
            input_device: InputDevice::default(),
            view: View::Offers(Vec::new()),
            number: 1,
            paid: String::new(),
            status: String::new(),
            focus: 0,
            t: 0.0,
            reduce_motion: false,
            pointer: None,
            charts: false,
        }
    }

    /// Takes what the open stop shows.
    pub fn open(&mut self, sim: &SimState) {
        let sector = &sim.sector;
        self.view = match (sim.pending_stop, sector.event) {
            (Some(Stop::Event), Some(id)) => View::Event(event_view(sim, id)),
            _ => View::Offers(sector.offers.clone()),
        };
        let event = matches!(self.view, View::Event(_));
        self.number = sector.number + if event { 1 } else { 2 };
        self.paid = if event { String::new() } else { sector.paid.clone() };
        self.status = format!("Hull {}/{}   Scrap {}", sim.player.hp, sim.player.max_hp, sim.items.scrap);
        self.focus = 0;
        self.t = 0.0;
        self.pointer = None;
        self.charts = sim.meta.charts();
    }

    pub fn is_event(&self) -> bool {
        matches!(self.view, View::Event(_))
    }

    fn count(&self) -> usize {
        match &self.view {
            View::Offers(o) => o.len(),
            View::Event(e) => e.choices.len(),
        }
    }

    fn enabled(&self, i: usize) -> bool {
        match &self.view {
            View::Offers(o) => i < o.len(),
            View::Event(e) => e.choices.get(i).is_some_and(|c| c.enabled),
        }
    }

    pub fn update(&mut self, dt: f32, view_w: u32, view_h: u32, reduce_motion: bool) {
        self.t += dt;
        self.reduce_motion = reduce_motion;
        if let Some([x, y]) = self.pointer {
            let l = self.layout(view_w, view_h);
            if let Some(i) = l.cards.iter().position(|r| r.contains(x, y)) {
                self.focus = i;
            }
        }
    }

    pub fn on_mouse_move(&mut self, x: f32, y: f32) {
        self.pointer = Some([x, y]);
    }

    pub fn on_mouse_press(&mut self, x: f32, y: f32, view_w: u32, view_h: u32) -> Option<usize> {
        let l = self.layout(view_w, view_h);
        let i = l.cards.iter().position(|r| r.contains(x, y))?;
        self.focus = i;
        self.pick(i)
    }

    /// `num` is a number key, `step` a left or right move, `confirm` Enter or Space.
    pub fn on_key(&mut self, num: Option<usize>, step: isize, confirm: bool) -> Option<usize> {
        let count = self.count().max(1) as isize;
        if step != 0 {
            self.pointer = None;
            self.focus = (self.focus as isize + step).rem_euclid(count) as usize;
        }
        if let Some(n) = num.filter(|&n| n < self.count()) {
            self.focus = n;
            return self.pick(n);
        }
        if confirm {
            return self.pick(self.focus);
        }
        None
    }

    fn pick(&self, i: usize) -> Option<usize> {
        (self.t >= ARM_S && self.enabled(i)).then_some(i)
    }

    fn layout(&self, view_w: u32, view_h: u32) -> Layout {
        let safe = ui_safe_rect(view_w, view_h);
        let n = self.count().max(1);
        let event = self.is_event();
        // Design sizes: card width and height, gap, and the header above.
        let (cw, ch, gap, head) = if event {
            (270.0, 220.0, 20.0, 150.0)
        } else {
            (290.0, 400.0, 22.0, 108.0)
        };
        let row = cw * 3.0 + gap * 2.0;
        let tall = head + ch + 34.0;
        let s = ui_scale(view_w, view_h)
            .max(1.0)
            .min(safe.w / (row + 24.0))
            .min(safe.h / (tall + 8.0));
        let cx = safe.x + safe.w * 0.5;
        let top = safe.y + safe.h * 0.5 + tall * 0.5 * s;
        let row = cw * n as f32 + gap * (n as f32 - 1.0);
        let cards = (0..n)
            .map(|i| {
                UiRect::new(
                    cx - row * 0.5 * s + i as f32 * (cw + gap) * s,
                    top - (head + ch) * s,
                    cw * s,
                    ch * s,
                )
            })
            .collect();
        Layout { s, cx, top, cards }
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
    ) {
        let (w, h) = (view_w as f32, view_h as f32);
        let l = self.layout(view_w, view_h);
        let (s, cx) = (l.s, l.cx);
        let at = |d: f32| l.top - d * s;
        ui_alpha.panel(0.0, 0.0, w, h, 0.0, linear_rgba([6, 8, 16], 226, 1.0));
        let line = |text: &mut TextBatch, value: &str, font: FontId, pt: f32, y: f32, color: [u8; 3]| {
            let px = pt_px(pt, s, pt.min(10.0));
            text.draw(
                fonts.fit_text(font, px, value, w * 0.94),
                font,
                px,
                cx,
                y,
                AlignX::Center,
                AlignY::Center,
                color,
                255,
                true,
            );
        };
        match &self.view {
            View::Offers(offers) => {
                let title = format!("SECTOR {}", self.number);
                line(ui_text, &title, FontId::Head, 30.0, at(26.0), TEXT);
                line(ui_text, "Choose where to go next", FontId::Regular, 13.0, at(58.0), MUTED);
                if !self.paid.is_empty() {
                    line(ui_text, &self.paid, FontId::Bold, 12.5, at(84.0), REWARD);
                }
                for (i, (offer, rect)) in offers.iter().zip(&l.cards).enumerate() {
                    self.draw_sector_card(*offer, *rect, i, s, ui_alpha, ui_add, ui_text, fonts);
                }
            }
            View::Event(event) => {
                line(ui_text, event.title, FontId::Head, 28.0, at(40.0), event.color);
                line(ui_text, event.story, FontId::Regular, 14.0, at(78.0), TEXT);
                line(ui_text, &self.status, FontId::Bold, 12.0, at(108.0), MUTED);
                let rule = 200.0 * s;
                ui_add.line(cx - rule, at(128.0), cx + rule, at(128.0), 1.4 * s, linear_rgba(event.color, 130, 1.2));
                for (i, (choice, rect)) in event.choices.iter().zip(&l.cards).enumerate() {
                    let r = *rect;
                    self.card_frame(r, i, event.color, choice.enabled, s, ui_alpha, ui_add);
                    let mid = r.x + r.w * 0.5;
                    let px = pt_px(19.0, s, 12.0);
                    ui_text.draw(
                        fonts.fit_text(FontId::Head, px, choice.label, r.w - 20.0 * s),
                        FontId::Head,
                        px,
                        mid,
                        r.y + r.h - 40.0 * s,
                        AlignX::Center,
                        AlignY::Center,
                        if choice.enabled { TEXT } else { MUTED },
                        255,
                        true,
                    );
                    let color = if choice.enabled { GOLD } else { MUTED };
                    wrapped(ui_text, fonts, &choice.detail, FontId::Regular, pt_px(15.0, s, 10.5), mid, r.y + r.h - 92.0 * s, r.w - 30.0 * s, 4, color);
                    let foot = if choice.enabled { format!("{}", i + 1) } else { "NOT ENOUGH".to_string() };
                    ui_text.draw(
                        foot,
                        FontId::Bold,
                        pt_px(10.0, s, 8.0),
                        mid,
                        r.y + 18.0 * s,
                        AlignX::Center,
                        AlignY::Center,
                        MUTED,
                        220,
                        false,
                    );
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn card_frame(
        &self,
        r: UiRect,
        i: usize,
        color: [u8; 3],
        enabled: bool,
        s: f32,
        ui_alpha: &mut SdfBatch,
        ui_add: &mut SdfBatch,
    ) {
        let on = self.focus == i && enabled;
        let fill = if on { mix_rgb(PANEL, color, 0.12) } else { PANEL };
        draw_panel(
            ui_alpha,
            r,
            12.0 * s,
            if on { 2.6 * s } else { 1.3 * s },
            fill,
            245,
            if enabled { color } else { MUTED },
            if on { 255 } else { 90 },
            8.0 * s,
        );
        if on {
            ui_add.line(
                r.x + 16.0 * s,
                r.y + r.h - 1.0,
                r.x + r.w - 16.0 * s,
                r.y + r.h - 1.0,
                2.2 * s,
                linear_rgba(color, 230, 1.5),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_sector_card(
        &self,
        offer: Offer,
        r: UiRect,
        i: usize,
        s: f32,
        ui_alpha: &mut SdfBatch,
        ui_add: &mut SdfBatch,
        ui_text: &mut TextBatch,
        fonts: &FontPack,
    ) {
        let def = sectors::def(offer.kind);
        let veiled = offer.hidden && !self.charts;
        let accent = if veiled { [190, 190, 215] } else { def.accent };
        self.card_frame(r, i, accent, true, s, ui_alpha, ui_add);
        let mid = r.x + r.w * 0.5;
        let down = |d: f32| r.y + r.h - d * s;
        let text = |t: &mut TextBatch, value: &str, font: FontId, pt: f32, d: f32, color: [u8; 3]| {
            let px = pt_px(pt, s, pt.min(9.5));
            t.draw(
                fonts.fit_text(font, px, value, r.w - 18.0 * s),
                font,
                px,
                mid,
                down(d),
                AlignX::Center,
                AlignY::Center,
                color,
                255,
                true,
            );
        };
        let name = if veiled { "? ? ?".to_string() } else { def.name.to_ascii_uppercase() };
        text(ui_text, &name, FontId::Head, 19.0, 30.0, TEXT);
        // Threat, as skulls.
        for k in 0..3u8 {
            let x = mid + (f32::from(k) - 1.0) * 30.0 * s;
            let lit = veiled || k < def.threat;
            draw_skull(ui_alpha, x, down(62.0), 9.5 * s, if !lit { [58, 66, 86] } else if veiled { MUTED } else { RULE });
            if veiled {
                ui_text.draw("?", FontId::Bold, pt_px(10.0, s, 8.0), x, down(61.0), AlignX::Center, AlignY::Center, PANEL, 255, false);
            }
        }
        // The arena in its colours, under its own sky.
        let centre = [mid, down(150.0)];
        let sky = if veiled { [90, 80, 120] } else { def.sky };
        ui_add.ellipse_glow(centre[0], centre[1], 138.0 * s, 80.0 * s, 1.3, linear_rgba(sky, 85, 1.0));
        if veiled {
            let pulse = if self.reduce_motion { 0.0 } else { self.t };
            ui_add.vortex(centre, 78.0 * s, 1.6, pulse, linear_rgba([150, 130, 220], 200, 1.0));
            text(ui_text, "?", FontId::Head, 40.0, 150.0, TEXT);
            text(ui_text, "UNKNOWN", FontId::Bold, 10.0, 222.0, MUTED);
        } else {
            let radius = 72.0 * s;
            ui_alpha.arena_floor(
                centre,
                [radius * SQRT_2 * ISO_SCALE_X, radius * SQRT_2 * ISO_SCALE_Y],
                10.0 + shape_index(def.shape),
                if self.reduce_motion { 0.0 } else { self.t },
                0.35,
                f32::from(offer.kind) / 17.0,
                linear_rgba(def.accent, 255, 1.0),
            );
            text(ui_text, shape_name(def.shape), FontId::Bold, 10.0, 222.0, mix_rgb(def.accent, MUTED, 0.3));
        }
        text(ui_text, "RULE", FontId::Bold, 9.5, 250.0, MUTED);
        let rule = if veiled { "Hidden until you arrive" } else { def.rule_text };
        let px = pt_px(14.0, s, 10.5);
        wrapped(ui_text, fonts, rule, FontId::Bold, px, mid, down(274.0), r.w - 24.0 * s, 2, RULE);
        text(ui_text, "REWARD", FontId::Bold, 9.5, 318.0, MUTED);
        let reward = if offer.hidden {
            format!("{}, plus a relic", def.reward.text())
        } else {
            def.reward.text().to_string()
        };
        wrapped(ui_text, fonts, &reward, FontId::Bold, px, mid, down(343.0), r.w - 24.0 * s, 2, REWARD);
        text(ui_text, &format!("{}", i + 1), FontId::Bold, 10.0, 384.0, MUTED);
    }
}

/// Centred lines, `y` being the middle of the first two.
#[allow(clippy::too_many_arguments)]
fn wrapped(
    text: &mut TextBatch,
    fonts: &FontPack,
    value: &str,
    font: FontId,
    px: f32,
    x: f32,
    y: f32,
    width: f32,
    max_lines: usize,
    color: [u8; 3],
) {
    let lines = fonts.wrap_lines(font, px, value, width);
    let step = px * 1.25;
    let first = y + step * 0.5 * (lines.len().min(2) as f32 - 1.0);
    for (i, line) in lines.iter().take(max_lines).enumerate() {
        text.draw(
            line.as_str(),
            font,
            px,
            x,
            first - i as f32 * step,
            AlignX::Center,
            AlignY::Center,
            color,
            255,
            true,
        );
    }
}

fn draw_skull(sdf: &mut SdfBatch, x: f32, y: f32, r: f32, color: [u8; 3]) {
    let bone = linear_rgba(color, 255, 1.0);
    let hole = linear_rgba([14, 18, 30], 255, 1.0);
    sdf.ellipse(x, y + r * 0.22, r, r * 0.9, 0.0, bone);
    sdf.panel(x - r * 0.55, y - r * 0.95, r * 1.1, r * 0.75, r * 0.2, bone);
    for side in [-1.0_f32, 1.0] {
        sdf.ellipse(x + side * r * 0.4, y + r * 0.1, r * 0.27, r * 0.3, side * 0.35, hole);
        sdf.line(x + side * r * 0.2, y - r * 0.9, x + side * r * 0.2, y - r * 0.55, r * 0.08, hole);
    }
    sdf.triangle([x, y - r * 0.12], [x - r * 0.14, y - r * 0.36], [x + r * 0.14, y - r * 0.36], hole);
}

fn diamond(sdf: &mut SdfBatch, x: f32, y: f32, r: f32, color: [f32; 4]) {
    sdf.triangle([x - r, y], [x, y + r], [x + r, y], color);
    sdf.triangle([x - r, y], [x, y - r], [x + r, y], color);
}

/// Waves in a sector and how many of them are cleared.
fn sector_waves(sim: &SimState) -> (u8, u8) {
    let every = sim.rules.boss_wave_every.clamp(1, 12) as u8;
    (sim.sector.waves_done.min(every), every)
}

fn sector_label(sim: &SimState) -> String {
    let def = sim.sector.def();
    if sim.sector.kind == 0 {
        format!("SECTOR 1  ·  {}", def.name)
    } else {
        format!("{}  ·  {}", def.name.to_ascii_uppercase(), def.rule_text)
    }
}

/// One line under the wave chip: the sector's name and rule, then a pip for each of its waves.
/// `top` is the upper edge of the strip.
#[allow(clippy::too_many_arguments)]
pub fn draw_sector_line(
    sim: &SimState,
    cx: f32,
    top: f32,
    max_w: f32,
    s: f32,
    sdf: &mut SdfBatch,
    text: &mut TextBatch,
    fonts: &FontPack,
) {
    let def = sim.sector.def();
    let (done, every) = sector_waves(sim);
    let step = 11.0 * s;
    let y = top - 6.0 * s;
    // A soft plate keeps the line readable over the fight.
    let plate = (fonts.measure(FontId::Bold, pt_px(10.0, s, 8.5), &sector_label(sim)).0 + 18.0 * s).min(max_w + 12.0 * s);
    sdf.panel(cx - plate * 0.5, y - 21.0 * s, plate, 27.0 * s, 7.0 * s, linear_rgba(PANEL, 165, 1.0));
    for i in 0..every {
        let x = cx + (f32::from(i) - (f32::from(every) - 1.0) * 0.5) * step;
        let boss = i + 1 == every;
        let color = if i < done {
            linear_rgba(def.accent, 255, 1.25)
        } else if i == done {
            linear_rgba(TEXT, 255, 1.2)
        } else {
            linear_rgba(if boss { GOLD } else { MUTED }, 105, 1.0)
        };
        diamond(sdf, x, y, if boss { 5.2 * s } else { 4.0 * s }, color);
    }
    let px = pt_px(10.0, s, 8.5);
    let label = sector_label(sim);
    text.draw(
        fonts.fit_text(FontId::Bold, px, &label, max_w),
        FontId::Bold,
        px,
        cx,
        y - 13.0 * s,
        AlignX::Center,
        AlignY::Center,
        mix_rgb(def.accent, TEXT, 0.45),
        245,
        true,
    );
}

/// What the pause screen shows of the route.
#[derive(Debug, Clone)]
pub struct Route {
    /// Accent of each finished sector, then the current one.
    colors: Vec<[u8; 3]>,
    label: String,
}

impl Route {
    pub fn of(sim: &SimState) -> Self {
        let def = sim.sector.def();
        let mut colors: Vec<[u8; 3]> = sim.sector.done.iter().map(|&k| sectors::def(k).accent).collect();
        colors.push(def.accent);
        let (done, every) = sector_waves(sim);
        let boss_wave = sim.wave + i32::from(every.saturating_sub(done).max(1)) - 1;
        let number = sim.sector.number + 1;
        let of = if number <= ROUTE_SECTORS { format!(" of {ROUTE_SECTORS}") } else { String::new() };
        Self {
            colors,
            label: format!("Sector {number}{of}  ·  {}  ·  Boss at wave {boss_wave}", def.name),
        }
    }

    /// Draws the strip centred on `cx`, `y`; about 34 design units tall.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, cx: f32, y: f32, max_w: f32, s: f32, sdf: &mut SdfBatch, text: &mut TextBatch, fonts: &FontPack) {
        let count = (ROUTE_SECTORS as usize).max(self.colors.len()).min(14);
        let step = (20.0 * s).min(max_w / count as f32);
        let current = self.colors.len() - 1;
        let first = self.colors.len().saturating_sub(count);
        for slot in 0..count {
            let i = first + slot;
            let x = cx + (slot as f32 - (count as f32 - 1.0) * 0.5) * step;
            let row = y + 8.0 * s;
            if slot + 1 < count {
                let tone = if i < current { 180 } else { 60 };
                sdf.line(x + 6.0 * s, row, x + step - 6.0 * s, row, 1.2 * s, linear_rgba(MUTED, tone, 1.0));
            }
            match self.colors.get(i) {
                Some(&c) if i == current => {
                    diamond(sdf, x, row, 8.0 * s, linear_rgba(TEXT, 255, 1.2));
                    diamond(sdf, x, row, 5.0 * s, linear_rgba(c, 255, 1.0));
                }
                Some(&c) => diamond(sdf, x, row, 5.0 * s, linear_rgba(c, 235, 1.0)),
                None => diamond(sdf, x, row, 4.0 * s, linear_rgba(ACCENT, 70, 1.0)),
            }
        }
        let px = pt_px(10.5, s, 9.0);
        text.draw(
            fonts.fit_text(FontId::Bold, px, &self.label, max_w),
            FontId::Bold,
            px,
            cx,
            y - 9.0 * s,
            AlignX::Center,
            AlignY::Center,
            TEXT,
            245,
            true,
        );
    }
}

/// The flash and light streaks of arriving in a new sector. `p` runs from 0 to 1.
#[allow(clippy::too_many_arguments)]
pub fn draw_warp(
    p: f32,
    color: [u8; 3],
    w: f32,
    h: f32,
    reduce_motion: bool,
    alpha: &mut SdfBatch,
    add: &mut SdfBatch,
) {
    let cover = (1.0 - p * 1.25).clamp(0.0, 1.0);
    let dark = mix_rgb([4, 6, 14], color, 0.12);
    // Oversized: the phone view scales the scene down around its centre.
    alpha.panel(-w, -h, 3.0 * w, 3.0 * h, 0.0, linear_rgba(dark, (255.0 * cover * cover.sqrt()) as u8, 1.0));
    if reduce_motion {
        return;
    }
    let (cx, cy) = (w * 0.5, h * 0.5);
    let reach = (w * w + h * h).sqrt() * 0.5;
    let fade = (1.0 - p).clamp(0.0, 1.0);
    for i in 0..60 {
        let k = i as f32;
        let angle = (k * 0.618_034).fract() * TAU;
        let at = ((k * 0.754_877).fract() * 0.7 + p * 1.3).min(1.4);
        let head = [cx + angle.cos() * reach * at, cy + angle.sin() * reach * at];
        let back = (at - 0.34 * fade).max(0.0);
        let tail = [cx + angle.cos() * reach * back, cy + angle.sin() * reach * back];
        add.comet(
            head,
            tail,
            2.0 + (k % 3.0),
            crate::render::vfx::CometStyle::Spark,
            p,
            k,
            linear_rgba(mix_rgb(color, [255, 255, 255], 0.35), (230.0 * fade) as u8, 1.3),
        );
    }
    add.star_flash([cx, cy], h * 0.5, p, 0.0, 1.0, linear_rgba(color, (190.0 * fade) as u8, 1.3));
}
