//! Settings: what each row holds, keyboard, gamepad and mouse handling, and the tabbed
//! desktop (and tablet) page. The compact phone page is in `screens.rs`.

use winit::keyboard::KeyCode;

use super::*;
use crate::input::bindings::{Action, Bindings, ACTIONS};
use crate::input::glyphs::controls_hint;
use crate::render::pacing::FRAME_LIMITS;
use crate::ui::theme::VIEW_ZOOM_STEPS;

const PHONE: bool = cfg!(target_os = "android");

/// One thing that can be changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Difficulty,
    Shape,
    ArenaSize,
    AutoFire,
    Visual,
    Key(Action),
    ResetKeys,
    PadEnabled,
    PadVibration,
    PadDeadzone,
    TouchStick,
    TouchHand,
    TouchDeadzone,
    TouchHaptics,
    TouchScale,
    TouchOpacity,
    Window,
    FrameLimit,
    Zoom,
    Shake,
    Fx,
    Motion,
    Colorblind,
    HudPlate,
    Music,
    Sfx,
}

impl Item {
    fn slider(self) -> Option<SliderId> {
        match self {
            Item::ArenaSize => Some(SliderId::ArenaMargin),
            Item::Music => Some(SliderId::MusicVolume),
            Item::Sfx => Some(SliderId::SfxVolume),
            _ => None,
        }
    }
}

/// Where keyboard and gamepad focus is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Focus {
    Tabs,
    At(usize, usize),
    Back,
}

struct Cell {
    item: Item,
    rect: UiRect,
    /// The clickable chips, or the slider track.
    parts: Vec<UiRect>,
}

struct Page {
    s: f32,
    panel: UiRect,
    tabs: [UiRect; 4],
    cells: Vec<Cell>,
    back: UiRect,
    label_x: f32,
    hint_y: f32,
}

fn on_off(on: bool) -> usize {
    usize::from(!on)
}

impl SettingsScreen {
    /// Called when the screen is shown. `in_run` is true when opened from the pause menu.
    pub fn open(&mut self, in_run: bool) {
        self.in_run = in_run;
        self.focus = Focus::At(0, 0);
        self.capturing = None;
        self.active_slider = None;
        self.back_btn.label = if in_run { "Back to Pause" } else { "Back to Menu" }.to_string();
    }

    /// The action waiting for a key press, if any.
    pub fn capturing(&self) -> Option<Action> {
        self.capturing
    }

    /// The key pressed while an action is waiting. Esc cancels; reserved keys are ignored.
    pub fn capture_key(&mut self, code: KeyCode) -> SettingsAction {
        let Some(action) = self.capturing else {
            return SettingsAction::None;
        };
        if code == KeyCode::Escape {
            self.capturing = None;
        } else if self.settings.bindings.assign(action, code) {
            self.capturing = None;
            return Self::settings_changed(false);
        }
        SettingsAction::None
    }

    /// The next tab (the Tab key, or the right bumper).
    pub fn next_tab(&mut self) {
        let i = PHONE_SETTINGS_TABS
            .iter()
            .position(|(t, _)| *t == self.tab)
            .unwrap_or(0);
        self.set_tab(PHONE_SETTINGS_TABS[(i + 1) % 4].0);
        if self.focus != Focus::Tabs {
            self.focus = Focus::At(0, 0);
        }
    }

    fn set_tab(&mut self, tab: SettingsTab) {
        self.tab = tab;
        self.capturing = None;
        self.active_slider = None;
    }

    /// Arena size would change a running (recorded) arena, so it waits for the next run.
    pub(super) fn enabled(&self, item: Item) -> bool {
        !(self.in_run && item == Item::ArenaSize)
    }

    /// The current tab's rows.
    fn rows(&self) -> Vec<Vec<Item>> {
        use Item::*;
        let touch = vec![
            vec![TouchStick, TouchHand],
            vec![TouchDeadzone, TouchHaptics],
            vec![TouchScale, TouchOpacity],
        ];
        match self.tab {
            SettingsTab::Gameplay if self.compact => vec![
                vec![Difficulty],
                vec![Shape],
                vec![AutoFire, Visual],
                vec![ArenaSize],
            ],
            SettingsTab::Gameplay => [Difficulty, Shape, ArenaSize, AutoFire, Visual]
                .map(|i| vec![i])
                .to_vec(),
            SettingsTab::Controls if self.compact || PHONE => touch,
            SettingsTab::Controls => {
                let key = |i: usize| Key(ACTIONS[i]);
                vec![
                    vec![key(0), key(5)],
                    vec![key(1), key(6)],
                    vec![key(2), key(7)],
                    vec![key(3), key(8)],
                    vec![key(4), ResetKeys],
                    vec![PadEnabled, PadVibration, PadDeadzone],
                ]
            }
            SettingsTab::Display if self.compact => {
                vec![vec![Shake, Fx], vec![Motion, Colorblind, HudPlate]]
            }
            SettingsTab::Display => {
                let desktop = [Window, FrameLimit, Zoom];
                desktop
                    .into_iter()
                    .filter(|_| !PHONE)
                    .chain([Shake, Fx, Motion, Colorblind, HudPlate])
                    .map(|i| vec![i])
                    .collect()
            }
            SettingsTab::Audio => vec![vec![Music], vec![Sfx]],
        }
    }

    /// Chip captions and the lit one, for the items drawn as a row of choices.
    fn choices(&self, item: Item) -> Option<(Vec<String>, Option<usize>)> {
        let words = |w: &[&str]| w.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let pick = |options: &[(&str, &str)], value: &str| {
            (
                options.iter().map(|o| o.1.to_string()).collect::<Vec<_>>(),
                options.iter().position(|o| o.0 == value),
            )
        };
        let s = &self.settings;
        Some(match item {
            Item::Difficulty => pick(DIFFICULTIES, &s.difficulty),
            Item::Shape => pick(MAP_TYPES, &s.map_type),
            Item::Shake => pick(SHAKE_LEVELS, &s.shake_level),
            Item::AutoFire => (words(&["On", "Off"]), Some(on_off(s.auto_shoot))),
            Item::Visual => (
                words(&["Pod Rig", "Classic"]),
                Some(on_off(self.use_player_art)),
            ),
            Item::Fx => (words(&["On", "Off"]), Some(on_off(self.enable_advanced_fx))),
            Item::Motion => (words(&["Full", "Low"]), Some(usize::from(s.reduced_motion))),
            Item::Colorblind => (words(&["On", "Off"]), Some(on_off(s.colorblind_palette))),
            Item::HudPlate => (words(&["On", "Off"]), Some(on_off(s.high_contrast_hud))),
            Item::Window => (
                words(&["980x620", "1280x720", "1600x900", "Fullscreen"]),
                Some(self.display_preset_index()),
            ),
            Item::FrameLimit => (
                FRAME_LIMITS.iter().map(|l| l.2.to_string()).collect(),
                Some(s.frame_limit as usize),
            ),
            Item::Zoom => {
                let mut labels = vec!["Auto".to_string()];
                labels.extend(VIEW_ZOOM_STEPS.iter().map(|z| format!("{z}%")));
                let active = match s.view_zoom {
                    None => Some(0),
                    Some(z) => VIEW_ZOOM_STEPS.iter().position(|v| *v == z).map(|i| i + 1),
                };
                (labels, active)
            }
            _ => return None,
        })
    }

    /// Caption of a single button.
    fn button_label(&self, item: Item) -> String {
        let s = &self.settings;
        let flag = |name: &str, on: bool| format!("{name}: {}", if on { "ON" } else { "OFF" });
        let pct = |v: f32| (v * 100.0).round() as i32;
        match item {
            Item::PadEnabled => flag("Gamepad", s.gamepad_enabled),
            Item::PadVibration => flag("Vibration", s.gamepad_vibration),
            Item::PadDeadzone => format!("Deadzone: {:.2}", s.gamepad_deadzone),
            Item::TouchStick => format!(
                "Stick: {}",
                TouchStickMode::from_setting(&s.touch_stick_mode).label()
            ),
            Item::TouchHand => TouchHandedness::from_setting(&s.touch_handedness)
                .label()
                .to_string(),
            Item::TouchDeadzone => format!("Deadzone: {}%", pct(s.touch_deadzone)),
            Item::TouchHaptics => flag("Haptics", s.touch_haptics),
            Item::TouchScale => format!("Control Size: {}%", pct(s.touch_scale)),
            Item::TouchOpacity => format!("Opacity: {}%", pct(s.touch_opacity)),
            Item::ResetKeys => "Reset to defaults".to_string(),
            _ => String::new(),
        }
    }

    fn title(&self, item: Item) -> String {
        let pct = |v: f32| (v * 100.0).round() as i32;
        match item {
            Item::Difficulty => "Difficulty".into(),
            Item::Shape => "Arena Shape".into(),
            Item::ArenaSize => format!("Arena Size {}%", pct(self.settings.arena_margin)),
            Item::AutoFire => "Auto-Fire".into(),
            Item::Visual => "Ship Visual".into(),
            Item::PadEnabled => "Controller".into(),
            Item::TouchStick => "Sticks".into(),
            Item::TouchDeadzone => "Feel".into(),
            Item::TouchScale => "Buttons".into(),
            Item::Window => "Window".into(),
            Item::FrameLimit => "Frame Limit".into(),
            Item::Zoom => "View Zoom".into(),
            Item::Shake => "Screen Shake".into(),
            Item::Fx => "Advanced FX".into(),
            Item::Motion => "Motion".into(),
            Item::Colorblind => "Colorblind".into(),
            Item::HudPlate => "HUD Plate".into(),
            Item::Music => format!("Music {}%", pct(self.settings.music_volume)),
            Item::Sfx => format!("Effects {}%", pct(self.settings.sfx_volume)),
            _ => String::new(),
        }
    }

    fn choose(&mut self, item: Item, index: usize) -> SettingsAction {
        let s = &mut self.settings;
        let on = index == 0;
        match item {
            Item::Difficulty => s.difficulty = DIFFICULTIES[index].0.to_string(),
            Item::Shape => s.map_type = MAP_TYPES[index].0.to_string(),
            Item::Shake => s.shake_level = SHAKE_LEVELS[index].0.to_string(),
            Item::AutoFire => s.auto_shoot = on,
            Item::Visual => self.use_player_art = on,
            Item::Fx => self.enable_advanced_fx = on,
            Item::Motion => s.reduced_motion = index == 1,
            Item::Colorblind => s.colorblind_palette = on,
            Item::HudPlate => s.high_contrast_hud = on,
            Item::Window => return self.select_display_preset(index),
            Item::FrameLimit => s.frame_limit = FRAME_LIMITS[index].0,
            Item::Zoom => s.view_zoom = index.checked_sub(1).map(|i| VIEW_ZOOM_STEPS[i]),
            _ => return self.activate(item),
        }
        Self::settings_changed(false)
    }

    /// Changes a setting by one step left or right.
    fn step(&mut self, item: Item, dir: isize) -> SettingsAction {
        if let Some(slider) = item.slider() {
            return self.adjust_slider_value(slider, dir);
        }
        if let Some((labels, active)) = self.choices(item) {
            let next = (active.unwrap_or(0) as isize + dir).rem_euclid(labels.len() as isize);
            return self.choose(item, next as usize);
        }
        if item == Item::PadDeadzone {
            self.settings.gamepad_deadzone =
                step_gamepad_deadzone(self.settings.gamepad_deadzone, dir);
            return Self::settings_changed(false);
        }
        self.activate(item)
    }

    fn activate(&mut self, item: Item) -> SettingsAction {
        let s = &mut self.settings;
        match item {
            Item::Key(action) => {
                self.capturing = Some(action);
                return SettingsAction::None;
            }
            Item::ResetKeys => s.bindings = Bindings::DEFAULT,
            Item::PadEnabled => s.gamepad_enabled = !s.gamepad_enabled,
            Item::PadVibration => s.gamepad_vibration = !s.gamepad_vibration,
            Item::PadDeadzone => s.gamepad_deadzone = cycle_gamepad_deadzone(s.gamepad_deadzone),
            Item::TouchStick => {
                s.touch_stick_mode = TouchStickMode::from_setting(&s.touch_stick_mode)
                    .toggled()
                    .as_str()
                    .to_string()
            }
            Item::TouchHand => {
                s.touch_handedness = TouchHandedness::from_setting(&s.touch_handedness)
                    .toggled()
                    .as_str()
                    .to_string()
            }
            Item::TouchDeadzone => s.touch_deadzone = cycle_touch_deadzone(s.touch_deadzone),
            Item::TouchHaptics => s.touch_haptics = !s.touch_haptics,
            Item::TouchScale => s.touch_scale = cycle_touch_scale(s.touch_scale),
            Item::TouchOpacity => s.touch_opacity = cycle_touch_opacity(s.touch_opacity),
            Item::Music | Item::Sfx | Item::ArenaSize => return SettingsAction::None,
            _ => return self.step(item, 1),
        }
        Self::settings_changed(false)
    }

    /// `dx` moves right, `dy` moves up.
    pub fn on_key_nav(
        &mut self,
        dx: isize,
        dy: isize,
        activate: bool,
        back: bool,
    ) -> SettingsAction {
        if self.capturing.is_some() {
            if back {
                self.capturing = None;
            }
            return SettingsAction::None;
        }
        if back {
            if self.active_slider.take().is_some() {
                return SettingsAction::None;
            }
            return SettingsAction::Back;
        }
        self.active_slider = None;
        let rows = self.rows();
        let open = |r: usize| rows[r].iter().any(|&i| self.enabled(i));
        if dy != 0 {
            let down = dy < 0;
            self.focus = match (self.focus, down) {
                (Focus::Tabs, true) => (0..rows.len())
                    .find(|&r| open(r))
                    .map_or(Focus::Back, |r| Focus::At(r, 0)),
                (Focus::Back, false) => (0..rows.len())
                    .rev()
                    .find(|&r| open(r))
                    .map_or(Focus::Tabs, |r| Focus::At(r, 0)),
                (Focus::At(r, c), true) => (r + 1..rows.len())
                    .find(|&r| open(r))
                    .map_or(Focus::Back, |r| Focus::At(r, c.min(rows[r].len() - 1))),
                (Focus::At(r, c), false) => (0..r.min(rows.len()))
                    .rev()
                    .find(|&r| open(r))
                    .map_or(Focus::Tabs, |r| Focus::At(r, c.min(rows[r].len() - 1))),
                (other, _) => other,
            };
            return SettingsAction::None;
        }
        match self.focus {
            Focus::Tabs => {
                if dx != 0 {
                    let i = self.tab_index() as isize;
                    self.set_tab(PHONE_SETTINGS_TABS[(i + dx.signum()).rem_euclid(4) as usize].0);
                } else if activate {
                    return self.on_key_nav(0, -1, false, false);
                }
            }
            Focus::Back if activate => return SettingsAction::Back,
            Focus::Back => {}
            Focus::At(r, c) => {
                let Some(row) = rows.get(r).filter(|row| !row.is_empty()) else {
                    return SettingsAction::None;
                };
                let c = c.min(row.len() - 1);
                if dx != 0 && row.len() > 1 {
                    let next = (c as isize + dx.signum()).clamp(0, row.len() as isize - 1);
                    self.focus = Focus::At(r, next as usize);
                } else if self.enabled(row[c]) {
                    if dx != 0 {
                        return self.step(row[c], dx.signum());
                    }
                    if activate {
                        return self.activate(row[c]);
                    }
                }
            }
        }
        SettingsAction::None
    }

    fn tab_index(&self) -> usize {
        PHONE_SETTINGS_TABS
            .iter()
            .position(|(t, _)| *t == self.tab)
            .unwrap_or(0)
    }

    fn focused_item(&self) -> Option<Item> {
        match self.focus {
            Focus::At(r, c) => self.rows().get(r)?.get(c).copied(),
            _ => None,
        }
    }

    pub(super) fn page_back(&self, view_w: u32, view_h: u32) -> UiRect {
        self.page(view_w, view_h).back
    }

    pub(super) fn slider_track(&self, sid: SliderId, view_w: u32, view_h: u32) -> Option<UiRect> {
        self.page(view_w, view_h)
            .cells
            .iter()
            .find(|c| c.item.slider() == Some(sid))
            .map(|c| c.parts[0])
    }

    fn page(&self, view_w: u32, view_h: u32) -> Page {
        let safe = ui_safe_rect(view_w, view_h);
        let s = ui_scale_cap(ui_scale(view_w, view_h), 1.30)
            .min(safe.h / 560.0)
            .min(safe.w / 780.0);
        let cx = safe.x + safe.w * 0.5;
        let w = (safe.w * 0.94).min(900.0 * s);
        let h = (safe.h - 24.0 * s).min(580.0 * s);
        let panel = UiRect::new(cx - w * 0.5, safe.y + (safe.h - h) * 0.5, w, h);
        let top = panel.y + panel.h;
        let pad = 24.0 * s;
        let gap = 8.0 * s;
        let tab_w = (w - 2.0 * pad - 3.0 * gap) / 4.0;
        let tabs = std::array::from_fn(|i| {
            UiRect::new(
                panel.x + pad + i as f32 * (tab_w + gap),
                top - 106.0 * s,
                tab_w,
                36.0 * s,
            )
        });
        let back = UiRect::new(cx - 110.0 * s, panel.y + 14.0 * s, 220.0 * s, 40.0 * s);
        let hint_y = back.y + back.h + 16.0 * s;
        let body_top = top - 122.0 * s;
        let body_bottom = hint_y + 16.0 * s;
        let rows = self.rows();
        let row_h = ((body_top - body_bottom) / rows.len().max(1) as f32).min(44.0 * s);
        let chip_h = (row_h - 8.0 * s).min(32.0 * s);
        let label_x = panel.x + pad;
        let ctl_x = label_x + 170.0 * s;
        let ctl_w = panel.x + w - pad - ctl_x;
        let split = |x: f32, y: f32, w: f32, n: usize| -> Vec<UiRect> {
            let cw = (w - gap * (n as f32 - 1.0)) / n as f32;
            (0..n)
                .map(|i| UiRect::new(x + i as f32 * (cw + gap), y, cw, chip_h))
                .collect()
        };
        let mut cells = Vec::new();
        for (r, row) in rows.iter().enumerate() {
            let y = body_top - (r as f32 + 1.0) * row_h + (row_h - chip_h) * 0.5;
            let grid = matches!(row.first(), Some(Item::Key(_)));
            let halves = split(label_x, y, w - 2.0 * pad, 2);
            let spread = split(ctl_x, y, ctl_w, row.len());
            for (c, &item) in row.iter().enumerate() {
                let (rect, parts) = if grid {
                    (halves[c], vec![halves[c]])
                } else if row.len() > 1 {
                    (spread[c], vec![spread[c]])
                } else if item.slider().is_some() {
                    let track =
                        UiRect::new(ctl_x, y + (chip_h - 10.0 * s) * 0.5, ctl_w, 10.0 * s);
                    (UiRect::new(ctl_x, y, ctl_w, chip_h), vec![track])
                } else {
                    let n = self.choices(item).map_or(1, |c| c.0.len());
                    // Two-way choices stay narrow; long rows share the full width.
                    let width = ctl_w.min((n as f32 * 150.0) * s);
                    let parts = split(ctl_x, y, width, n);
                    (UiRect::new(ctl_x, y, width, chip_h), parts)
                };
                cells.push(Cell { item, rect, parts });
            }
        }
        Page {
            s,
            panel,
            tabs,
            cells,
            back,
            label_x,
            hint_y,
        }
    }

    pub(super) fn on_page_press(
        &mut self,
        x: f32,
        y: f32,
        view_w: u32,
        view_h: u32,
    ) -> SettingsAction {
        let page = self.page(view_w, view_h);
        // A click while an action waits for its key cancels the wait.
        self.capturing = None;
        if page.back.contains(x, y) {
            self.active_slider = None;
            return SettingsAction::Back;
        }
        if let Some(i) = page.tabs.iter().position(|t| t.contains(x, y)) {
            self.set_tab(PHONE_SETTINGS_TABS[i].0);
            self.focus = Focus::Tabs;
            return SettingsAction::None;
        }
        let rows = self.rows();
        for cell in &page.cells {
            let hit = if let Some(slider) = cell.item.slider() {
                let t = cell.parts[0];
                UiRect::new(t.x - 10.0, t.y - 12.0, t.w + 20.0, t.h + 24.0)
                    .contains(x, y)
                    .then_some((0, Some(slider)))
            } else {
                cell.parts
                    .iter()
                    .position(|p| p.contains(x, y))
                    .map(|i| (i, None))
            };
            let Some((index, slider)) = hit else {
                continue;
            };
            if !self.enabled(cell.item) {
                return SettingsAction::None;
            }
            for (r, row) in rows.iter().enumerate() {
                if let Some(c) = row.iter().position(|i| *i == cell.item) {
                    self.focus = Focus::At(r, c);
                }
            }
            if let Some(slider) = slider {
                self.active_slider = Some(slider);
                return self.set_slider_from_x(slider, x, view_w, view_h);
            }
            return if self.choices(cell.item).is_some() {
                self.choose(cell.item, index)
            } else {
                self.activate(cell.item)
            };
        }
        SettingsAction::None
    }

    fn footer_hint(&self) -> String {
        if let Some(action) = self.capturing {
            return format!("Press a key for {}  ·  Esc cancels", action.title());
        }
        let d = self.input_device;
        match d {
            InputDevice::KeyboardMouse => format!(
                "Arrows move and change  ·  Tab next tab  ·  {} select  ·  {} back",
                confirm_label(d),
                back_label(d)
            ),
            InputDevice::Gamepad => format!(
                "D-Pad move and change  ·  RB next tab  ·  {} select  ·  {} back",
                confirm_label(d),
                back_label(d)
            ),
            InputDevice::Touch => "Tap a setting to change it".to_string(),
        }
    }

    pub(super) fn draw_page(
        &self,
        ui_alpha: &mut SdfBatch,
        ui_add: &mut SdfBatch,
        ui_text: &mut TextBatch,
        view_w: u32,
        view_h: u32,
    ) {
        let page = self.page(view_w, view_h);
        let s = page.s;
        let [mx, my] = self.hovered_pos;
        let over = |r: UiRect| self.has_pointer && r.contains(mx, my);
        let px = |base: f32| (base * s).max(10.0);
        ui_alpha.panel(
            0.0,
            0.0,
            view_w as f32,
            view_h as f32,
            0.0,
            linear_rgba(BACKGROUND, 195, 1.0),
        );
        let panel = page.panel;
        draw_panel(ui_alpha, panel, 16.0 * s, 1.5 * s, PANEL, 238, ACCENT, 95, 6.0 * s);
        let top = panel.y + panel.h;
        let right = panel.x + panel.w - (page.label_x - panel.x);
        ui_text.draw_hdr(
            "SETTINGS",
            FontId::Head,
            px(30.0),
            page.label_x,
            top - 36.0 * s,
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
            px(13.0),
            right,
            top - 36.0 * s,
            AlignX::Right,
            AlignY::Center,
            MUTED,
            230,
            false,
        );
        for (i, (tab, label)) in PHONE_SETTINGS_TABS.iter().enumerate() {
            draw_chip(
                ui_alpha,
                ui_text,
                page.tabs[i],
                label,
                self.tab == *tab,
                over(page.tabs[i]),
                ACCENT,
                px(15.0),
                s,
                1.0,
            );
        }

        let focused = self.focused_item();
        let mut ring: Option<UiRect> = None;
        let label = |text: &mut TextBatch, value: String, x: f32, y: f32, size: f32, color| {
            text.draw(
                value,
                FontId::Bold,
                size,
                x,
                y,
                AlignX::Left,
                AlignY::Center,
                color,
                255,
                true,
            );
        };
        for cell in &page.cells {
            let item = cell.item;
            let enabled = self.enabled(item);
            let is_focused = focused == Some(item);
            let cy = cell.rect.y + cell.rect.h * 0.5;
            let note = match item {
                Item::Difficulty | Item::Shape => "(next run)",
                Item::ArenaSize if self.in_run => "(next run)",
                _ => "",
            };
            let title = self.title(item);
            if !title.is_empty() {
                let shift = if note.is_empty() { 0.0 } else { 7.0 * s };
                label(ui_text, title, page.label_x, cy + shift, px(16.0), TEXT);
                if !note.is_empty() {
                    label(ui_text, note.to_string(), page.label_x, cy - 10.0 * s, px(11.0), MUTED);
                }
            }
            if let Item::Key(action) = item {
                let waiting = self.capturing == Some(action);
                let r = cell.rect;
                draw_chip(
                    ui_alpha, ui_text, r, "", waiting, over(r), ACCENT, px(14.0), s, 1.0,
                );
                label(ui_text, action.title().to_string(), r.x + 14.0 * s, cy, px(15.0), TEXT);
                let cap = UiRect::new(r.x + r.w - 130.0 * s, r.y + 3.0 * s, 122.0 * s, r.h - 6.0 * s);
                draw_chip(
                    ui_alpha,
                    ui_text,
                    cap,
                    if waiting {
                        "Press a key"
                    } else {
                        self.settings.bindings.label(action)
                    },
                    true,
                    false,
                    if waiting { GOLD } else { ACCENT },
                    px(13.0),
                    s,
                    1.0,
                );
                if is_focused {
                    ring = Some(r);
                }
            } else if item.slider().is_some() {
                let track = cell.parts[0];
                let value = match item {
                    Item::Music => self.settings.music_volume,
                    Item::Sfx => self.settings.sfx_volume,
                    _ => {
                        (self.settings.arena_margin - ARENA_MARGIN_MIN)
                            / (ARENA_MARGIN_MAX - ARENA_MARGIN_MIN)
                    }
                };
                if item == Item::ArenaSize {
                    draw_arena_mark(ui_alpha, ui_text, track, s);
                }
                draw_slider(
                    ui_alpha,
                    track,
                    value.clamp(0.0, 1.0),
                    if enabled { ACCENT } else { MUTED },
                    enabled && over(cell.rect),
                    self.active_slider == item.slider(),
                    false,
                    s,
                );
                if is_focused {
                    ring = Some(cell.rect);
                }
            } else if let Some((labels, active)) = self.choices(item) {
                for (i, chip) in cell.parts.iter().enumerate() {
                    draw_chip(
                        ui_alpha,
                        ui_text,
                        *chip,
                        &labels[i],
                        active == Some(i),
                        over(*chip),
                        ACCENT,
                        px(14.0),
                        s,
                        1.0,
                    );
                    let icon = match item {
                        Item::Difficulty => Some(IconId::from_difficulty(DIFFICULTIES[i].0)),
                        Item::Shape => Some(IconId::from_arena(MAP_TYPES[i].0)),
                        _ => None,
                    };
                    if let Some(icon) = icon {
                        draw_icon(
                            icon,
                            chip.x + 17.0 * s,
                            chip.y + chip.h * 0.5,
                            8.5 * s,
                            ACCENT,
                            1.0,
                            self.t,
                            self.settings.reduced_motion || active != Some(i),
                            ui_alpha,
                            ui_add,
                        );
                    }
                }
                if is_focused {
                    ring = Some(active.map_or(cell.rect, |i| cell.parts[i]));
                }
            } else {
                let r = cell.parts[0];
                let lit = match item {
                    Item::PadEnabled => self.settings.gamepad_enabled,
                    Item::PadVibration => self.settings.gamepad_vibration,
                    Item::TouchHaptics => self.settings.touch_haptics,
                    _ => false,
                };
                draw_chip(
                    ui_alpha,
                    ui_text,
                    r,
                    &self.button_label(item),
                    lit,
                    over(r),
                    SUCCESS,
                    px(14.0),
                    s,
                    1.0,
                );
                if is_focused {
                    ring = Some(r);
                }
            }
        }

        if self.tab == SettingsTab::Controls && !PHONE {
            let note = if self.input_device == InputDevice::Gamepad {
                controls_hint(self.input_device)
            } else {
                "Arrows also move. Esc also pauses. Click or select an action to rebind it."
                    .to_string()
            };
            let low = page.cells.iter().map(|c| c.rect.y).fold(f32::MAX, f32::min);
            ui_text.draw(
                note,
                FontId::Regular,
                px(13.0),
                panel.x + panel.w * 0.5,
                (low - 24.0 * s).max(page.hint_y + 22.0 * s),
                AlignX::Center,
                AlignY::Center,
                MUTED,
                230,
                false,
            );
        }
        ui_text.draw(
            self.footer_hint(),
            FontId::Regular,
            px(13.0),
            panel.x + panel.w * 0.5,
            page.hint_y,
            AlignX::Center,
            AlignY::Center,
            if self.capturing.is_some() { GOLD } else { MUTED },
            235,
            false,
        );
        draw_button(ui_alpha, ui_text, page.back, &self.back_btn, px(17.0), s);
        draw_icon(
            IconId::NavBack,
            page.back.x + 20.0 * s,
            page.back.y + page.back.h * 0.5,
            8.0 * s,
            ACCENT,
            1.0,
            self.t,
            self.settings.reduced_motion,
            ui_alpha,
            ui_add,
        );
        match self.focus {
            Focus::Tabs => ring = Some(page.tabs[self.tab_index()]),
            Focus::Back => ring = Some(page.back),
            Focus::At(..) => {}
        }
        if let Some(r) = ring {
            focus_ring(ui_alpha, r, s);
        }
    }

    /// Keyboard and gamepad focus on the phone page.
    pub(super) fn draw_phone_focus(&self, p: &PhoneSettingsLayout, ui_alpha: &mut SdfBatch) {
        if self.input_device == InputDevice::Touch {
            return;
        }
        let chosen = |options: &[(&str, &str)], value: &str| {
            options.iter().position(|o| o.0 == value).unwrap_or(0)
        };
        let rect = match self.focus {
            Focus::Tabs => Some(p.tabs[self.tab_index()]),
            Focus::Back => Some(p.back_btn),
            Focus::At(..) => self.focused_item().and_then(|item| {
                Some(match item {
                    Item::Difficulty => {
                        p.diff_btns[chosen(DIFFICULTIES, &self.settings.difficulty)]
                    }
                    Item::Shape => p.map_btns[chosen(MAP_TYPES, &self.settings.map_type)],
                    Item::AutoFire => p.btn_auto,
                    Item::Visual => p.btn_pod,
                    Item::ArenaSize => p.arena_slider,
                    Item::TouchStick => p.btn_stick_mode,
                    Item::TouchHand => p.btn_handedness,
                    Item::TouchDeadzone => p.btn_deadzone,
                    Item::TouchHaptics => p.btn_haptics,
                    Item::TouchScale => p.btn_scale,
                    Item::TouchOpacity => p.btn_opacity,
                    Item::Shake => p.btn_shake,
                    Item::Fx => p.btn_fx,
                    Item::Motion => p.btn_motion,
                    Item::Colorblind => p.btn_colorblind,
                    Item::HudPlate => p.btn_contrast,
                    Item::Music => p.music_slider,
                    Item::Sfx => p.sfx_slider,
                    _ => return None,
                })
            }),
        };
        if let Some(r) = rect {
            focus_ring(ui_alpha, r, p.s);
        }
    }
}

fn focus_ring(ui_alpha: &mut SdfBatch, rect: UiRect, s: f32) {
    let pad = 3.0 * s;
    ui_alpha.panel_outline(
        rect.x - pad,
        rect.y - pad,
        rect.w + pad * 2.0,
        rect.h + pad * 2.0,
        8.0 * s,
        2.0 * s,
        linear_rgba([205, 242, 255], 235, 1.25),
    );
}
