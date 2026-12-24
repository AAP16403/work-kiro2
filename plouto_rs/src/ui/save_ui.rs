//! The small dialog used for saved runs (confirmations and notices) and the "Restoring run" cover.

use crate::render::sdf::{linear_rgba, SdfBatch};
use crate::render::text::{AlignX, AlignY, FontId, FontPack, TextBatch};
use crate::ui::theme::{
    draw_button, draw_panel, pt_px, ui_density, ui_safe_rect, ui_scale, ButtonStyle, UiRect,
    ACCENT, TEXT,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogKind {
    NewRun { daily: bool },
    EndRun,
    Restart,
    Quit,
    Notice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogAction {
    None,
    Confirm,
    Cancel,
}

pub struct Dialog {
    pub kind: DialogKind,
    title: &'static str,
    body: String,
    /// Confirm (if any) then dismiss.
    labels: (Option<&'static str>, &'static str),
    /// True while the confirm button has focus. Questions start on the safe answer.
    on_confirm: bool,
}

struct Layout {
    s: f32,
    panel: UiRect,
    confirm: Option<UiRect>,
    cancel: UiRect,
    lines: Vec<String>,
    body_px: f32,
}

impl Dialog {
    fn new(
        kind: DialogKind,
        title: &'static str,
        body: impl Into<String>,
        labels: (Option<&'static str>, &'static str),
    ) -> Self {
        Self {
            kind,
            title,
            body: body.into(),
            labels,
            on_confirm: false,
        }
    }

    pub fn new_run(daily: bool) -> Self {
        Self::new(
            DialogKind::NewRun { daily },
            "Start a new run?",
            "Your saved run ends and pays out its Stardust.",
            (Some("Start new"), "Keep it"),
        )
    }

    pub fn end_run() -> Self {
        Self::new(
            DialogKind::EndRun,
            "End this run?",
            "It can't be continued. You keep the Stardust it earned.",
            (Some("End run"), "Keep playing"),
        )
    }

    pub fn restart() -> Self {
        Self::new(
            DialogKind::Restart,
            "Restart the run?",
            "This run ends and pays out its Stardust. A new one starts.",
            (Some("Restart"), "Keep playing"),
        )
    }

    pub fn quit() -> Self {
        Self::new(
            DialogKind::Quit,
            "Quit PLOUTO?",
            "Your progress is saved.",
            (Some("Quit"), "Stay"),
        )
    }

    pub fn notice(body: impl Into<String>) -> Self {
        Self::new(DialogKind::Notice, "Saved run", body, (None, "OK"))
    }

    pub fn body(&self) -> &str {
        &self.body
    }

    fn layout(&self, fonts: &FontPack, view_w: u32, view_h: u32) -> Layout {
        let safe = ui_safe_rect(view_w, view_h);
        let d = ui_density();
        let s = ui_scale(view_w, view_h)
            .max(d)
            .min(safe.h / 260.0)
            .min(safe.w / 500.0);
        let (cx, cy) = safe.center();
        let body_px = pt_px(13.0, s, 10.0);
        let w = 480.0 * s;
        let lines = fonts.wrap_lines(FontId::Regular, body_px, &self.body, w - 40.0 * s);
        let h = (150.0 + lines.len() as f32 * 20.0) * s;
        let panel = UiRect::new(cx - w * 0.5, cy - h * 0.5, w, h);
        let (bw, bh, gap) = (190.0 * s, 46.0 * s, 16.0 * s);
        let y = panel.y + 20.0 * s;
        let (confirm, cancel) = if self.labels.0.is_some() {
            (
                Some(UiRect::new(cx - bw - gap * 0.5, y, bw, bh)),
                UiRect::new(cx + gap * 0.5, y, bw, bh),
            )
        } else {
            (None, UiRect::new(cx - bw * 0.5, y, bw, bh))
        };
        Layout {
            s,
            panel,
            confirm,
            cancel,
            lines,
            body_px,
        }
    }

    pub fn on_press(
        &self,
        fonts: &FontPack,
        x: f32,
        y: f32,
        view_w: u32,
        view_h: u32,
    ) -> DialogAction {
        let l = self.layout(fonts, view_w, view_h);
        if l.confirm.is_some_and(|r| r.contains(x, y)) {
            DialogAction::Confirm
        } else if l.cancel.contains(x, y) {
            DialogAction::Cancel
        } else {
            DialogAction::None
        }
    }

    /// `side` is -1 or 1 for a move left or right.
    pub fn on_key(&mut self, side: isize, activate: bool, esc: bool) -> DialogAction {
        if esc {
            return DialogAction::Cancel;
        }
        if side != 0 && self.labels.0.is_some() {
            self.on_confirm = side < 0;
        }
        match (activate, self.on_confirm) {
            (false, _) => DialogAction::None,
            (true, true) => DialogAction::Confirm,
            (true, false) => DialogAction::Cancel,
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
        pointer: Option<[f32; 2]>,
    ) {
        let l = self.layout(fonts, view_w, view_h);
        let s = l.s;
        let p = l.panel;
        cover(ui_alpha, ui_add, ui_text, view_w, view_h);
        draw_panel(
            ui_alpha,
            p,
            14.0 * s,
            1.6 * s,
            [10, 20, 34],
            250,
            ACCENT,
            130,
            8.0 * s,
        );
        let cx = p.x + p.w * 0.5;
        ui_text.draw(
            self.title,
            FontId::Head,
            pt_px(20.0, s, 14.0),
            cx,
            p.y + p.h - 34.0 * s,
            AlignX::Center,
            AlignY::Center,
            TEXT,
            250,
            true,
        );
        for (i, line) in l.lines.iter().enumerate() {
            ui_text.draw(
                line,
                FontId::Regular,
                l.body_px,
                cx,
                p.y + p.h - (70.0 + i as f32 * 20.0) * s,
                AlignX::Center,
                AlignY::Center,
                [198, 213, 232],
                245,
                false,
            );
        }
        let hovered = |r: UiRect| pointer.is_some_and(|[x, y]| r.contains(x, y));
        let mut button = |rect: UiRect, label: &str, focused: bool, base, hover| {
            let mut style = ButtonStyle::new(label, base, hover);
            style.focused = focused;
            style.hover_t = if focused || hovered(rect) { 1.0 } else { 0.0 };
            draw_button(ui_alpha, ui_text, rect, &style, pt_px(14.0, s, 11.0), s);
        };
        if let (Some(rect), Some(label)) = (l.confirm, self.labels.0) {
            button(rect, label, self.on_confirm, [145, 70, 88], [215, 100, 120]);
        }
        let focused = !self.on_confirm || l.confirm.is_none();
        button(l.cancel, self.labels.1, focused, [60, 145, 195], ACCENT);
    }
}

/// Hides what is underneath. Text is drawn after every panel, so it has to be dropped.
fn cover(
    ui_alpha: &mut SdfBatch,
    ui_add: &mut SdfBatch,
    ui_text: &mut TextBatch,
    view_w: u32,
    view_h: u32,
) {
    ui_add.clear();
    ui_text.clear();
    ui_alpha.panel(
        0.0,
        0.0,
        view_w as f32,
        view_h as f32,
        0.0,
        linear_rgba([4, 8, 16], 225, 1.0),
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_restoring(
    ui_alpha: &mut SdfBatch,
    ui_add: &mut SdfBatch,
    ui_text: &mut TextBatch,
    view_w: u32,
    view_h: u32,
    progress: f32,
) {
    cover(ui_alpha, ui_add, ui_text, view_w, view_h);
    let s = ui_scale(view_w, view_h).max(ui_density());
    let (cx, cy) = ui_safe_rect(view_w, view_h).center();
    ui_text.draw(
        "Restoring run",
        FontId::Head,
        pt_px(20.0, s, 14.0),
        cx,
        cy + 20.0 * s,
        AlignX::Center,
        AlignY::Center,
        TEXT,
        250,
        true,
    );
    let w = 280.0 * s;
    let (x, y, h) = (cx - w * 0.5, cy - 14.0 * s, 8.0 * s);
    ui_alpha.panel(x, y, w, h, h * 0.5, linear_rgba([28, 40, 62], 255, 1.0));
    let fill = (w * progress.clamp(0.0, 1.0)).max(h);
    ui_alpha.panel(x, y, fill, h, h * 0.5, linear_rgba(ACCENT, 240, 1.0));
}
