use std::sync::atomic::{AtomicU32, Ordering};

use crate::render::sdf::{linear_rgba, linear_rgba_f, mix_rgb, SdfBatch};
use crate::render::text::{AlignX, AlignY, FontId, TextBatch};

pub const BACKGROUND: [u8; 3] = [9, 16, 26];
pub const PANEL: [u8; 3] = [10, 20, 34];
pub const ACCENT: [u8; 3] = [155, 205, 255];
pub const TEXT: [u8; 3] = [224, 236, 255];
pub const MUTED: [u8; 3] = [166, 184, 202];
pub const DANGER: [u8; 3] = [200, 70, 90];
pub const SUCCESS: [u8; 3] = [45, 170, 125];
pub const GOLD: [u8; 3] = [255, 212, 95];

static UI_DENSITY_BITS: AtomicU32 = AtomicU32::new(1.0f32.to_bits());
static UI_INSET_LEFT_BITS: AtomicU32 = AtomicU32::new(0.0f32.to_bits());
static UI_INSET_TOP_BITS: AtomicU32 = AtomicU32::new(0.0f32.to_bits());
static UI_INSET_RIGHT_BITS: AtomicU32 = AtomicU32::new(0.0f32.to_bits());
static UI_INSET_BOTTOM_BITS: AtomicU32 = AtomicU32::new(0.0f32.to_bits());

/// Sets Android's physical-pixel scale per density-independent pixel.
pub fn set_ui_density(density: f32) {
    let safe = if density.is_finite() {
        density.clamp(0.75, 4.0)
    } else {
        1.0
    };
    UI_DENSITY_BITS.store(safe.to_bits(), Ordering::Relaxed);
}

/// Stores physical safe-area insets (top-down OS window coordinates) for Android UI layout.
pub fn set_ui_safe_insets(insets: crate::android_platform::SafeInsets) {
    let clean = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
    UI_INSET_LEFT_BITS.store(clean(insets.left).to_bits(), Ordering::Relaxed);
    UI_INSET_TOP_BITS.store(clean(insets.top).to_bits(), Ordering::Relaxed);
    UI_INSET_RIGHT_BITS.store(clean(insets.right).to_bits(), Ordering::Relaxed);
    UI_INSET_BOTTOM_BITS.store(clean(insets.bottom).to_bits(), Ordering::Relaxed);
}

/// Returns physical safe-area insets (left, top, right, bottom); zero on desktop.
#[inline]
pub fn ui_safe_insets() -> crate::android_platform::SafeInsets {
    if cfg!(target_os = "android") {
        crate::android_platform::SafeInsets::new(
            f32::from_bits(UI_INSET_LEFT_BITS.load(Ordering::Relaxed)),
            f32::from_bits(UI_INSET_TOP_BITS.load(Ordering::Relaxed)),
            f32::from_bits(UI_INSET_RIGHT_BITS.load(Ordering::Relaxed)),
            f32::from_bits(UI_INSET_BOTTOM_BITS.load(Ordering::Relaxed)),
        )
    } else {
        crate::android_platform::SafeInsets::ZERO
    }
}

/// Safe content rectangle in y-up screen coordinates for menus and overlays.
#[inline]
pub fn ui_safe_rect(width: u32, height: u32) -> UiRect {
    let w = width.max(1) as f32;
    let h = height.max(1) as f32;
    if !cfg!(target_os = "android") {
        return UiRect::new(0.0, 0.0, w, h);
    }
    let ins = ui_safe_insets().clamped_for(w, h);
    let d = ui_density();
    let pad_x = (12.0 * d).min(w * 0.05);
    let pad_y = (10.0 * d).min(h * 0.05);
    let left = ins.left.max(pad_x);
    let right = ins.right.max(pad_x);
    let top = ins.top.max(pad_y);
    let bottom = ins.bottom.max(pad_y);
    UiRect::new(
        left,
        bottom,
        (w - left - right).max(1.0),
        (h - top - bottom).max(1.0),
    )
}

/// True on compact Android landscape phones where dedicated touch-first layouts apply.
#[inline]
pub fn is_compact_phone(width: u32, height: u32) -> bool {
    cfg!(target_os = "android") && ui_logical_dimensions(width, height).1 < 600.0
}

/// Android physical pixels per density-independent pixel; desktop UI uses a 1:1 scale.
#[inline]
pub fn ui_density() -> f32 {
    if cfg!(target_os = "android") {
        f32::from_bits(UI_DENSITY_BITS.load(Ordering::Relaxed)).clamp(0.75, 4.0)
    } else {
        1.0
    }
}

/// Returns viewport dimensions in Android dp, or desktop pixels.
#[inline]
pub fn ui_logical_dimensions(width: u32, height: u32) -> (f32, f32) {
    let density = ui_density();
    (
        width.max(1) as f32 / density,
        height.max(1) as f32 / density,
    )
}

/// Pure formula used on Android to normalize combat-world framing across phones
/// and tablets regardless of OS density bucketing.
#[inline]
pub fn compute_android_world_scale(width: f32, height: f32) -> f32 {
    (width.max(1.0) / 960.0)
        .min(height.max(1.0) / 580.0)
        .clamp(0.45, 8.0)
}

/// Desktop view zoom in percent; 0 is Auto. Display only: the simulation never sees it.
static VIEW_ZOOM_PERCENT: AtomicU32 = AtomicU32::new(0);

/// The zoom choices offered in the settings, besides Auto.
pub const VIEW_ZOOM_STEPS: [u16; 7] = [80, 90, 100, 110, 125, 140, 150];

/// Sets the desktop view zoom in percent; `None` is Auto.
pub fn set_ui_view_zoom(percent: Option<u16>) {
    let p = percent.map_or(0, |p| u32::from(p.clamp(80, 150)));
    VIEW_ZOOM_PERCENT.store(p, Ordering::Relaxed);
}

/// Auto zoom: 100% up to 1080 lines, then in step with the height, at most 150%.
pub fn auto_view_zoom(height: f32) -> f32 {
    (height / 1080.0).clamp(1.0, 1.5)
}

/// Unified combat-world display scale (physical pixels per simulation unit).
#[inline]
pub fn ui_world_scale(width: f32, height: f32) -> f32 {
    if cfg!(target_os = "android") {
        return compute_android_world_scale(width, height);
    }
    match VIEW_ZOOM_PERCENT.load(Ordering::Relaxed) {
        0 => auto_view_zoom(height),
        p => p as f32 / 100.0,
    }
}

/// The scale that sizes the simulation's view. It ignores the player's view zoom, so
/// nothing recorded depends on that setting.
#[inline]
pub fn sim_world_scale(width: f32, height: f32) -> f32 {
    if cfg!(target_os = "android") {
        compute_android_world_scale(width, height)
    } else {
        1.0
    }
}

/// Responsive physical-pixel scale from the 980×620 logical design canvas.
#[inline]
pub fn ui_scale(width: u32, height: u32) -> f32 {
    let density = ui_density();
    let (w, h) = ui_logical_dimensions(width, height);
    let min_scale = if cfg!(target_os = "android") {
        0.55
    } else {
        0.85
    };
    (w / 980.0).min(h / 620.0).clamp(min_scale, 1.85) * density
}

/// Caps a UI scale using design units while keeping Android dimensions density-aware.
#[inline]
pub fn ui_scale_cap(scale: f32, max_design_scale: f32) -> f32 {
    scale.min(max_design_scale * ui_density())
}

/// Height-based scale cap in design units, converted back to physical pixels on Android.
#[inline]
pub fn ui_scale_height_cap(
    height: u32,
    reference_height: f32,
    min_design_scale: f32,
    max_design_scale: f32,
) -> f32 {
    let density = ui_density();
    ((height.max(1) as f32 / density) / reference_height).clamp(min_design_scale, max_design_scale)
        * density
}

/// Scales a font in design pixels while keeping clamp bounds in dp on Android.
#[inline]
pub fn ui_scaled_font_px(
    base_design_px: f32,
    scale: f32,
    min_design_px: f32,
    max_design_px: f32,
) -> f32 {
    let density = ui_density();
    (base_design_px * scale).clamp(min_design_px * density, max_design_px * density)
}

/// Convert Pyglet reference font size (pt at 96 dpi) into crisp pixel height.
#[inline]
pub fn pt_px(base_pt: f32, scale: f32, min_pt: f32) -> f32 {
    (base_pt * scale).max(min_pt * ui_density()) * (96.0 / 72.0)
}

#[derive(Debug, Clone, Copy, Default)]
pub struct UiRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl UiRect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    #[inline]
    pub fn contains(&self, px: f32, py: f32) -> bool {
        let slop = if cfg!(target_os = "android") {
            // Keep touch slop modest so tightly stacked chips never steal taps from neighbors;
            // controls that need 48 dp targets use explicit hit rects.
            f32::from_bits(UI_DENSITY_BITS.load(Ordering::Relaxed)) * 4.0
        } else {
            0.0
        };
        px >= self.x - slop
            && px <= self.x + self.w + slop
            && py >= self.y - slop
            && py <= self.y + self.h + slop
    }

    #[inline]
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }
}

/// Frosted indie glass panel with drop shadow, subtle glow border, and top highlight edge.
#[allow(clippy::too_many_arguments)]
pub fn draw_panel(
    batch: &mut SdfBatch,
    rect: UiRect,
    corner_r: f32,
    edge_px: f32,
    fill_rgb: [u8; 3],
    fill_alpha: u8,
    accent_rgb: [u8; 3],
    accent_alpha: u8,
    shadow_offset: f32,
) {
    if shadow_offset > 0.1 {
        batch.panel(
            rect.x + shadow_offset,
            rect.y - shadow_offset,
            rect.w,
            rect.h,
            corner_r,
            linear_rgba([2, 4, 10], 110, 1.0),
        );
    }
    batch.panel(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        corner_r,
        linear_rgba(fill_rgb, fill_alpha, 1.0),
    );
    if edge_px > 0.1 && accent_alpha > 0 {
        batch.panel_outline(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            corner_r,
            edge_px,
            linear_rgba(accent_rgb, accent_alpha, 1.0),
        );
    }
    // Subtle top specular highlight strip
    if rect.h > 14.0 && rect.w > 18.0 {
        let pad = (corner_r * 0.6).max(4.0);
        batch.line(
            rect.x + pad,
            rect.y + rect.h - 1.5,
            rect.x + rect.w - pad,
            rect.y + rect.h - 1.5,
            1.4,
            linear_rgba([255, 255, 255], 34, 1.0),
        );
    }
}

#[derive(Debug, Clone)]
pub struct ButtonStyle {
    pub label: String,
    pub base_col: [u8; 3],
    pub hover_col: [u8; 3],
    pub text_col: [u8; 3],
    pub hover_t: f32,
    pub selected: bool,
    pub focused: bool,
    pub alpha: f32,
}

impl ButtonStyle {
    pub fn new(label: impl Into<String>, base_col: [u8; 3], hover_col: [u8; 3]) -> Self {
        Self {
            label: label.into(),
            base_col,
            hover_col,
            text_col: TEXT,
            hover_t: 0.0,
            selected: false,
            focused: false,
            alpha: 1.0,
        }
    }

    pub fn update_hover(&mut self, hovered: bool, dt: f32, reduce_motion: bool) {
        let target = if hovered || self.selected || self.focused {
            1.0
        } else {
            0.0
        };
        if reduce_motion {
            self.hover_t = target;
        } else {
            let k = (dt * 14.0).clamp(0.0, 1.0);
            self.hover_t += (target - self.hover_t) * k;
        }
    }
}

pub fn draw_button(
    sdf: &mut SdfBatch,
    text: &mut TextBatch,
    rect: UiRect,
    btn: &ButtonStyle,
    font_px: f32,
    scale: f32,
) {
    if btn.alpha <= 0.01 {
        return;
    }
    let hover = btn.hover_t.clamp(0.0, 1.0);
    let hover_eased = hover * hover * (3.0 - 2.0 * hover);
    let r = rect;
    let corner = (7.0 * scale).clamp(4.0, 12.0);

    let bg = mix_rgb(btn.base_col, btn.hover_col, hover_eased * 0.85);
    let bg_dark = mix_rgb(
        PANEL,
        bg,
        0.36 + 0.30 * hover_eased + if btn.selected { 0.25 } else { 0.0 },
    );
    let edge_col = mix_rgb(btn.base_col, [255, 255, 255], 0.35 + 0.45 * hover_eased);

    if hover > 0.05 || btn.focused || btn.selected {
        sdf.panel_outline(
            r.x - 2.0,
            r.y - 2.0,
            r.w + 4.0,
            r.h + 4.0,
            corner + 2.0,
            2.2,
            linear_rgba_f(
                edge_col,
                (0.32 * hover_eased + if btn.focused { 0.45 } else { 0.0 }) * btn.alpha,
                1.0,
            ),
        );
    }

    draw_panel(
        sdf,
        r,
        corner,
        1.8,
        bg_dark,
        ((208.0 + 36.0 * hover_eased) * btn.alpha) as u8,
        edge_col,
        ((120.0 + 115.0 * hover_eased) * btn.alpha) as u8,
        3.0 * scale,
    );

    // Subtle accent left/bottom micro-bar on active buttons
    let accent_bar_col = mix_rgb(btn.hover_col, [255, 255, 255], 0.25);
    sdf.panel(
        r.x + 10.0 * scale,
        r.y + 3.0 * scale,
        r.w - 20.0 * scale,
        2.0 * scale,
        1.0,
        linear_rgba_f(accent_bar_col, (0.45 + 0.45 * hover_eased) * btn.alpha, 1.0),
    );

    let (cx, cy) = r.center();
    let txt_col = if btn.selected || hover_eased > 0.5 {
        mix_rgb(btn.text_col, [255, 255, 255], 0.5)
    } else {
        btn.text_col
    };
    text.draw_hdr(
        btn.label.as_str(),
        FontId::Bold,
        font_px,
        cx,
        cy,
        AlignX::Center,
        AlignY::Center,
        txt_col,
        btn.alpha,
        true,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_chip(
    sdf: &mut SdfBatch,
    text: &mut TextBatch,
    rect: UiRect,
    label: &str,
    active: bool,
    hovered: bool,
    accent: [u8; 3],
    font_px: f32,
    scale: f32,
    alpha: f32,
) {
    let corner = (6.0 * scale).clamp(3.0, 10.0);
    let fill = if active {
        mix_rgb(PANEL, accent, 0.34)
    } else if hovered {
        mix_rgb(PANEL, accent, 0.16)
    } else {
        PANEL
    };
    let border = if active {
        accent
    } else if hovered {
        mix_rgb(MUTED, accent, 0.6)
    } else {
        mix_rgb(PANEL, MUTED, 0.45)
    };
    draw_panel(
        sdf,
        rect,
        corner,
        if active { 2.0 } else { 1.4 },
        fill,
        ((if active { 235.0 } else { 190.0 }) * alpha) as u8,
        border,
        ((if active {
            230.0
        } else if hovered {
            180.0
        } else {
            95.0
        }) * alpha) as u8,
        2.0 * scale,
    );
    let (cx, cy) = rect.center();
    let txt_col = if active {
        [248, 252, 255]
    } else if hovered {
        TEXT
    } else {
        MUTED
    };
    text.draw_hdr(
        label,
        FontId::Bold,
        font_px,
        cx,
        cy,
        AlignX::Center,
        AlignY::Center,
        txt_col,
        alpha,
        true,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_slider(
    sdf: &mut SdfBatch,
    track: UiRect,
    frac: f32,
    accent: [u8; 3],
    hovered: bool,
    grabbed: bool,
    focused: bool,
    scale: f32,
) {
    let f = frac.clamp(0.0, 1.0);
    let corner = (track.h * 0.5).max(2.0);
    if focused || grabbed {
        sdf.panel_outline(
            track.x - 4.0,
            track.y - 4.0,
            track.w + 8.0,
            track.h + 8.0,
            corner + 3.0,
            1.8,
            linear_rgba(accent, if grabbed { 220 } else { 150 }, 1.0),
        );
    }
    sdf.panel(
        track.x,
        track.y,
        track.w,
        track.h,
        corner,
        linear_rgba([24, 34, 52], 235, 1.0),
    );
    let fill_w = (track.w * f).max(0.0);
    if fill_w > 1.0 {
        sdf.panel(
            track.x,
            track.y,
            fill_w,
            track.h,
            corner,
            linear_rgba(accent, if hovered || grabbed { 255 } else { 225 }, 1.0),
        );
    }
    let kx = track.x + fill_w;
    let ky = track.y + track.h * 0.5;
    let kr = (track.h * 0.85
        + if grabbed {
            2.5
        } else if hovered {
            1.5
        } else {
            0.0
        })
        * scale.clamp(0.85, 1.3);
    sdf.circle(kx, ky, kr, linear_rgba([245, 250, 255], 255, 1.0));
    sdf.ring(kx, ky, kr, kr, 1.6, linear_rgba(accent, 235, 1.0));
}

#[cfg(test)]
mod tests {
    use super::compute_android_world_scale;

    #[test]
    fn android_world_scale_normalizes_phones_and_tablets() {
        // Small phone (1280x720) -> visible sim view ~1031x580 instead of cramped 640x360 dp
        let phone = compute_android_world_scale(1280.0, 720.0);
        assert!((phone - 720.0 / 580.0).abs() < 1e-4);
        assert!((720.0 / phone - 580.0).abs() < 1.0);

        // Tall 20:9 phone (2400x1080) -> same vertical framing, wider horizontal FOV
        let tall = compute_android_world_scale(2400.0, 1080.0);
        assert!((1080.0 / tall - 580.0).abs() < 1.0);
        assert!(2400.0 / tall > 1250.0);

        // High-res tablet (2880x1800) -> bold, larger ships instead of tiny 1:1 dp framing
        let tablet = compute_android_world_scale(2880.0, 1800.0);
        assert!((tablet - 3.0).abs() < 1e-4);
        assert!((2880.0 / tablet - 960.0).abs() < 1.0);
        assert!((1800.0 / tablet - 600.0).abs() < 1.0);
    }
}
