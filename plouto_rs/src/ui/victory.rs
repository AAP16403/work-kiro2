//! The screen shown when the final boss falls: the boss's name breaks apart, VICTORY rises in
//! gold, then the run's numbers and the choice to carry on or finish.

use crate::input::glyphs::InputDevice;
use crate::render::icons::mutations::draw_mutation_icon;
use crate::render::sdf::{linear_rgba, SdfBatch};
use crate::render::text::{AlignX, AlignY, FontId, FontPack, TextBatch};
use crate::render::vfx::CometStyle;
use crate::save::wins::clock;
use crate::sim::mutations::mutation_def;
use crate::ui::theme::{
    draw_button, draw_panel, pt_px, ui_safe_rect, ui_scale, ButtonStyle, UiRect, ACCENT,
    BACKGROUND, GOLD, MUTED, PANEL, TEXT,
};

/// Confirm and click do nothing before this.
const SKIP_AFTER_S: f32 = 0.6;
const REVEAL_S: f32 = 3.2;
/// Pause after a skip, so a mashed key cannot choose a button unseen.
const ARM_S: f32 = 0.5;
const WHITE_GOLD: [u8; 3] = [255, 240, 205];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VictoryAction {
    None,
    EnterEndless,
    Finish,
}

/// What the run looked like when it was won.
#[derive(Debug, Clone, Default)]
pub struct VictoryStats {
    pub boss: String,
    pub time_s: f32,
    pub score: i32,
    pub level: i32,
    pub kills: i32,
    pub perfect_dodges: u32,
    /// Mutations owned, as (key, level).
    pub build: Vec<(String, u8)>,
    /// Doctrine and strongest family, empty when the run had neither.
    pub families: String,
    pub stardust: i32,
}

pub struct VictoryScreen {
    pub input_device: InputDevice,
    pub stats: VictoryStats,
    t: f32,
    armed_at: f32,
    key_guard_released: bool,
    finish_selected: bool,
    pointer: Option<[f32; 2]>,
    reduce_motion: bool,
    btn_endless: ButtonStyle,
    btn_finish: ButtonStyle,
}

impl Default for VictoryScreen {
    fn default() -> Self {
        Self::new()
    }
}

struct Layout {
    s: f32,
    cx: f32,
    top: f32,
    endless: UiRect,
    finish: UiRect,
}

impl VictoryScreen {
    pub fn new() -> Self {
        Self {
            input_device: InputDevice::default(),
            stats: VictoryStats::default(),
            t: 0.0,
            armed_at: REVEAL_S,
            key_guard_released: false,
            finish_selected: false,
            pointer: None,
            reduce_motion: false,
            btn_endless: ButtonStyle::new("Enter Endless", [176, 122, 40], [235, 176, 70]),
            btn_finish: ButtonStyle::new("Finish Run", [90, 115, 155], ACCENT),
        }
    }

    pub fn open(&mut self, stats: VictoryStats, any_confirm_held: bool) {
        self.stats = stats;
        self.t = 0.0;
        self.armed_at = REVEAL_S;
        self.key_guard_released = !any_confirm_held;
        self.finish_selected = false;
        self.pointer = None;
    }

    pub fn update(&mut self, dt: f32, view_w: u32, view_h: u32, held: bool, reduce_motion: bool) {
        self.t += dt;
        self.reduce_motion = reduce_motion;
        if !held {
            self.key_guard_released = true;
        }
        let l = Self::layout(view_w, view_h);
        let alpha = self.stage(2.5, REVEAL_S);
        for (btn, rect, mine) in [
            (&mut self.btn_endless, l.endless, false),
            (&mut self.btn_finish, l.finish, true),
        ] {
            btn.alpha = alpha;
            btn.focused = self.pointer.is_none() && self.finish_selected == mine;
            let hovered = self.pointer.is_some_and(|[x, y]| rect.contains(x, y));
            btn.update_hover(hovered, dt, reduce_motion);
        }
    }

    pub fn on_mouse_move(&mut self, x: f32, y: f32) {
        self.pointer = Some([x, y]);
    }

    pub fn select_finish(&mut self, finish: bool) {
        self.pointer = None;
        self.finish_selected = finish;
    }

    /// True while the reveal is still playing; a press then only skips it.
    fn skip(&mut self) -> bool {
        if self.t >= self.armed_at {
            return false;
        }
        if self.t >= SKIP_AFTER_S && self.t < REVEAL_S {
            self.t = REVEAL_S;
            self.armed_at = REVEAL_S + ARM_S;
        }
        true
    }

    pub fn on_confirm_key(&mut self) -> VictoryAction {
        if !self.key_guard_released || self.skip() {
            return VictoryAction::None;
        }
        if self.finish_selected {
            VictoryAction::Finish
        } else {
            VictoryAction::EnterEndless
        }
    }

    pub fn on_mouse_press(&mut self, x: f32, y: f32, view_w: u32, view_h: u32) -> VictoryAction {
        if self.skip() {
            return VictoryAction::None;
        }
        let l = Self::layout(view_w, view_h);
        if l.endless.contains(x, y) {
            VictoryAction::EnterEndless
        } else if l.finish.contains(x, y) {
            VictoryAction::Finish
        } else {
            VictoryAction::None
        }
    }

    fn stage(&self, start: f32, end: f32) -> f32 {
        let t = if self.reduce_motion { REVEAL_S } else { self.t };
        let p = ((t - start) / (end - start)).clamp(0.0, 1.0);
        p * p * (3.0 - 2.0 * p)
    }

    /// Everything is laid out on a 440 unit tall column, measured down from `top`.
    fn layout(view_w: u32, view_h: u32) -> Layout {
        let safe = ui_safe_rect(view_w, view_h);
        let s = ui_scale(view_w, view_h).min(safe.h / 440.0);
        let cx = safe.x + safe.w * 0.5;
        let top = safe.y + safe.h * 0.5 + 215.0 * s;
        let bw = (200.0 * s).min(safe.w * 0.42);
        let bh = 46.0 * s;
        let gap = 22.0 * s;
        let y = top - 420.0 * s;
        Layout {
            s,
            cx,
            top,
            endless: UiRect::new(cx - bw - gap * 0.5, y, bw, bh),
            finish: UiRect::new(cx + gap * 0.5, y, bw, bh),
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
    ) {
        let (w, h) = (view_w as f32, view_h as f32);
        let l = Self::layout(view_w, view_h);
        let (s, cx) = (l.s, l.cx);
        let at = |d: f32| l.top - d * s;
        let time = if self.reduce_motion { 0.0 } else { self.t };

        let veil = self.stage(0.0, 0.7);
        ui_alpha.panel(0.0, 0.0, w, h, 0.0, linear_rgba([8, 7, 14], (228.0 * veil) as u8, 1.0));

        // Gold light: slow rays fanning from behind the title, and glints rising through them.
        let light = self.stage(0.4, 2.2);
        let source = [cx, at(58.0)];
        let reach = w.max(h) * 1.1;
        for i in 0..14 {
            let k = i as f32;
            let angle = k / 14.0 * std::f32::consts::TAU + time * 0.04 + (k * 2.4).sin() * 0.12;
            // Nested wedges give each ray a soft edge.
            for layer in 1..=5 {
                let half = (0.018 + (k % 3.0) * 0.008) * layer as f32;
                let tip = |a: f32| [source[0] + a.cos() * reach, source[1] + a.sin() * reach];
                ui_add.triangle(
                    source,
                    tip(angle - half),
                    tip(angle + half),
                    linear_rgba(GOLD, (3.0 * light) as u8, 1.0),
                );
            }
        }
        ui_add.ellipse_glow(cx, at(70.0), 420.0 * s, 150.0 * s, 1.6, linear_rgba(GOLD, (40.0 * light) as u8, 1.0));
        if !self.reduce_motion {
            for i in 0..26 {
                let k = i as f32;
                let x = (k * 0.618_034).fract() * w;
                let rise = (k * 0.754_877 + time * (0.03 + (k % 5.0) * 0.007)).fract();
                let fade = (rise * (1.0 - rise) * 4.0).min(1.0) * light;
                ui_add.star_flash(
                    [x, rise * h],
                    (7.0 + (k % 4.0) * 3.0) * s,
                    (time * 0.35 + k * 0.29).fract() * 0.7,
                    k,
                    0.0,
                    linear_rgba(GOLD, (170.0 * fade) as u8, 1.2),
                );
            }
        }

        self.draw_shatter(ui_add, ui_text, fonts, cx, at(58.0), s, w);

        // VICTORY rises out of the flash.
        let title = self.stage(1.1, 1.8);
        if title > 0.0 {
            if !self.reduce_motion {
                let burst = ((self.t - 1.1) / 0.9).clamp(0.0, 1.0);
                if burst < 1.0 {
                    ui_add.star_flash(
                        [cx, at(58.0)],
                        300.0 * s,
                        burst,
                        0.0,
                        1.0,
                        linear_rgba(WHITE_GOLD, 210, 1.4),
                    );
                }
            }
            let px = pt_px(58.0, s, 34.0) * (1.0 + 0.18 * (1.0 - title));
            ui_text.draw_hdr(
                "VICTORY",
                FontId::Head,
                px,
                cx,
                at(58.0),
                AlignX::Center,
                AlignY::Center,
                GOLD,
                1.35 * title,
                true,
            );
        }

        let sub = self.stage(1.5, 2.0);
        let line = format!("{} DEFEATED", self.stats.boss);
        let px = pt_px(17.0, s, 12.0);
        ui_text.draw(
            fonts.fit_text(FontId::Head, px, &line, w * 0.92),
            FontId::Head,
            px,
            cx,
            at(108.0),
            AlignX::Center,
            AlignY::Center,
            WHITE_GOLD,
            (255.0 * sub) as u8,
            true,
        );
        let rule = 230.0 * s * sub;
        ui_add.line(cx - rule, at(128.0), cx + rule, at(128.0), 1.4 * s, linear_rgba(GOLD, (170.0 * sub) as u8, 1.2));

        // Six numbers, one after another.
        let st = &self.stats;
        let tiles: [(&str, String); 6] = [
            ("TIME", clock(st.time_s as i32)),
            ("SCORE", st.score.to_string()),
            ("LEVEL", st.level.to_string()),
            ("KILLS", st.kills.to_string()),
            ("PERFECT DODGES", st.perfect_dodges.to_string()),
            ("STARDUST", format!("+{}", st.stardust)),
        ];
        let gap = 8.0 * s;
        let row_w = (690.0 * s).min(w * 0.94);
        let tile_w = (row_w - gap * 5.0) / 6.0;
        for (i, (label, value)) in tiles.iter().enumerate() {
            let a = self.stage(1.7 + i as f32 * 0.08, 2.2 + i as f32 * 0.08);
            let x = cx - row_w * 0.5 + i as f32 * (tile_w + gap);
            if a <= 0.0 {
                continue;
            }
            let y = at(206.0) - (1.0 - a) * 10.0 * s;
            let edge = if *label == "STARDUST" { GOLD } else { ACCENT };
            draw_panel(
                ui_alpha,
                UiRect::new(x, y, tile_w, 58.0 * s),
                8.0 * s,
                1.4 * s,
                BACKGROUND,
                (215.0 * a) as u8,
                edge,
                (140.0 * a) as u8,
                0.0,
            );
            let label_px = pt_px(11.0, s, 10.0);
            ui_text.draw(
                fonts.fit_text(FontId::Bold, label_px, label, tile_w - 6.0 * s),
                FontId::Bold,
                label_px,
                x + tile_w * 0.5,
                y + 43.0 * s,
                AlignX::Center,
                AlignY::Center,
                MUTED,
                (240.0 * a) as u8,
                true,
            );
            let value_px = pt_px(18.0, s, 12.0);
            ui_text.draw(
                fonts.fit_text(FontId::Head, value_px, value, tile_w - 6.0 * s),
                FontId::Head,
                value_px,
                x + tile_w * 0.5,
                y + 19.0 * s,
                AlignX::Center,
                AlignY::Center,
                if edge == GOLD { GOLD } else { TEXT },
                (255.0 * a) as u8,
                true,
            );
        }

        self.draw_build(ui_alpha, ui_add, ui_text, &l, row_w);

        let note = self.stage(2.4, 2.9);
        let note_px = pt_px(13.0, s, 11.0);
        ui_text.draw(
            fonts.fit_text(
                FontId::Regular,
                note_px,
                "Your win is saved. Endless gets harder every 5 waves.",
                w * 0.92,
            ),
            FontId::Regular,
            note_px,
            cx,
            at(346.0),
            AlignX::Center,
            AlignY::Center,
            MUTED,
            (245.0 * note) as u8,
            true,
        );

        let bpx = pt_px(15.5, s, 11.5);
        draw_button(ui_alpha, ui_text, l.endless, &self.btn_endless, bpx, s);
        draw_button(ui_alpha, ui_text, l.finish, &self.btn_finish, bpx, s);
    }

    /// The boss's name, letter by letter, breaking into shards.
    #[allow(clippy::too_many_arguments)]
    fn draw_shatter(
        &self,
        ui_add: &mut SdfBatch,
        ui_text: &mut TextBatch,
        fonts: &FontPack,
        cx: f32,
        y: f32,
        s: f32,
        w: f32,
    ) {
        if self.reduce_motion || self.t >= 1.7 {
            return;
        }
        let name = &self.stats.boss;
        let mut px = pt_px(40.0, s, 22.0);
        let width = fonts.measure(FontId::Head, px, name).0;
        if width > w * 0.9 {
            px *= w * 0.9 / width;
        }
        let total = fonts.measure(FontId::Head, px, name).0;
        let broken = ((self.t - 0.55) / 0.85).clamp(0.0, 1.0);
        let fade_in = (self.t / 0.3).clamp(0.0, 1.0);
        let mut x = cx - total * 0.5;
        for (i, ch) in name.chars().enumerate() {
            let text = ch.to_string();
            // A lone space measures as nothing, so measure it between two letters.
            let adv = if ch == ' ' {
                fonts.measure(FontId::Head, px, "I I").0 - fonts.measure(FontId::Head, px, "II").0
            } else {
                fonts.measure(FontId::Head, px, &text).0
            };
            let mid = x + adv * 0.5;
            x += adv;
            if ch == ' ' {
                continue;
            }
            let k = i as f32;
            // Outwards from the middle, up and down in turn, so letters never pile up.
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            let push = broken * broken;
            let dx = (mid - cx) * 0.9 * push;
            let dy = side * (50.0 + (k * 37.0) % 60.0) * s * push;
            let alpha = fade_in * (1.0 - broken);
            ui_text.draw_hdr(
                text,
                FontId::Head,
                px,
                mid + dx,
                y + dy,
                AlignX::Center,
                AlignY::Center,
                [255, 186, 120],
                1.2 * alpha,
                true,
            );
            if broken > 0.0 {
                for j in 0..2 {
                    let reach = 1.4 + j as f32 * 0.7;
                    let (ex, ey) = (dx * reach, dy * reach * if j == 0 { 1.0 } else { -0.6 });
                    let head = [mid + ex, y + ey];
                    let tail = [mid + ex * 0.7, y + ey * 0.7];
                    ui_add.comet(
                        head,
                        tail,
                        2.4 * s,
                        CometStyle::Spark,
                        self.t,
                        k + j as f32 * 9.0,
                        linear_rgba(GOLD, (220.0 * (1.0 - broken)) as u8, 1.4),
                    );
                }
            }
        }
    }

    fn draw_build(
        &self,
        ui_alpha: &mut SdfBatch,
        ui_add: &mut SdfBatch,
        ui_text: &mut TextBatch,
        l: &Layout,
        row_w: f32,
    ) {
        let s = l.s;
        let a = self.stage(2.2, 2.8);
        if a <= 0.0 || (self.stats.build.is_empty() && self.stats.families.is_empty()) {
            return;
        }
        let head = if self.stats.families.is_empty() {
            "YOUR BUILD".to_string()
        } else {
            format!("YOUR BUILD  ·  {}", self.stats.families)
        };
        ui_text.draw(
            head,
            FontId::Bold,
            pt_px(11.0, s, 10.0),
            l.cx,
            l.top - 232.0 * s,
            AlignX::Center,
            AlignY::Center,
            MUTED,
            (240.0 * a) as u8,
            true,
        );
        // Two rows of up to twelve icons, with the level under each.
        let shown = &self.stats.build[..self.stats.build.len().min(24)];
        let step = (row_w / 12.0).min(44.0 * s);
        for (row, chunk) in shown.chunks(12).enumerate() {
            let y = l.top - (260.0 + row as f32 * 46.0) * s;
            let left = l.cx - step * chunk.len() as f32 * 0.5;
            for (i, (key, level)) in chunk.iter().enumerate() {
                let x = left + step * (i as f32 + 0.5);
                let accent = mutation_def(key).map_or(MUTED, |d| d.accent);
                draw_panel(
                    ui_alpha,
                    UiRect::new(x - 17.0 * s, y - 20.0 * s, 34.0 * s, 40.0 * s),
                    7.0 * s,
                    1.2 * s,
                    PANEL,
                    (220.0 * a) as u8,
                    accent,
                    (150.0 * a) as u8,
                    0.0,
                );
                // The icon painter has no alpha, so icons appear once their tiles are mostly in.
                if a > 0.6 {
                    draw_mutation_icon(
                        key,
                        x,
                        y + 3.0 * s,
                        11.0 * s,
                        accent,
                        self.t,
                        self.reduce_motion,
                        ui_alpha,
                        ui_add,
                    );
                }
                ui_text.draw(
                    level.to_string(),
                    FontId::Bold,
                    pt_px(8.0, s, 7.0),
                    x,
                    y - 13.0 * s,
                    AlignX::Center,
                    AlignY::Center,
                    TEXT,
                    (240.0 * a) as u8,
                    true,
                );
            }
        }
    }
}
