//! Sky and arena floor. Both are drawn per pixel by `sdf_shader.wgsl` (kinds 5 and 6), so the CPU
//! only sends one instance each plus the rim beacons.
use std::f32::consts::{SQRT_2, TAU};

use crate::render::sdf::{linear_rgba, linear_rgba_f, mix_rgb, SdfBatch};
use crate::sim::config::{
    CROSS_ARM_RATIO, DIAMOND_EXTENT_RATIO, DONUT_INNER_RATIO, ISO_SCALE_X, ISO_SCALE_Y, MAP_CROSS,
    MAP_DIAMOND, MAP_DONUT,
};
use crate::sim::math::{to_iso_cam, Vec2};

/// Planet radius as a share of the view height.
const PLANET_SIZE: f32 = 0.27;

/// Light colour of the arena. Each shape opens in its own hue; later sectors bring theirs.
fn arena_accent(map_type: &str, sector: i32) -> [u8; 3] {
    let base = match map_type {
        MAP_DONUT => [176, 128, 255],
        MAP_CROSS => [255, 178, 92],
        MAP_DIAMOND => [96, 236, 208],
        _ => [84, 176, 255],
    };
    sector_tint(sector).unwrap_or(base)
}

fn sector_tint(sector: i32) -> Option<[u8; 3]> {
    match sector.rem_euclid(5) {
        0 => None,
        1 => Some([170, 112, 255]),
        2 => Some([255, 160, 82]),
        3 => Some([76, 226, 185]),
        _ => Some([255, 108, 150]),
    }
}

fn unit(angle: f32) -> Vec2 {
    Vec2::new(angle.cos(), angle.sin())
}

#[derive(Default)]
pub struct ParallaxStarfield {
    /// Sector whose tint colours the nebula. The world renderer sets it every frame.
    pub sector: i32,
    /// Nebula colour of the sector's mood, when it has its own.
    pub mood: Option<[u8; 3]>,
    /// Screen centre and x radius of a circular floor, which hides the sky behind it.
    pub round_floor: Option<([f32; 2], f32)>,
}

impl ParallaxStarfield {
    pub fn new() -> Self {
        Self::default()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        alpha_batch: &mut SdfBatch,
        _add_batch: &mut SdfBatch,
        _view_w: f32,
        _view_h: f32,
        motion_t: f32,
        camera_world: Option<Vec2>,
        combat_intensity: f32,
        enabled: bool,
    ) {
        let cam = camera_world.unwrap_or(Vec2::ZERO);
        let cam_iso = [
            (cam.x - cam.y) * ISO_SCALE_X,
            (cam.x + cam.y) * ISO_SCALE_Y,
        ];
        let tint = self
            .mood
            .or_else(|| sector_tint(self.sector))
            .unwrap_or([120, 84, 230]);
        alpha_batch.sky(
            cam_iso,
            motion_t,
            combat_intensity.clamp(0.0, 1.0),
            enabled,
            PLANET_SIZE,
            camera_world.and(self.round_floor),
            linear_rgba(tint, 255, 1.0),
        );
    }
}

/// Rim beacon positions, rebuilt only when the arena changes.
#[derive(Default)]
pub struct FloorGeometryCache {
    /// Light colour of the sector's mood, when it has its own.
    pub mood: Option<[u8; 3]>,
    key: Option<(String, u32)>,
    beacons: Vec<Vec2>,
}

impl FloorGeometryCache {
    pub fn new() -> Self {
        Self::default()
    }

    fn rebuild(&mut self, map_type: &str, r: f32) {
        let fresh = self
            .key
            .as_ref()
            .is_some_and(|(map, bits)| map == map_type && *bits == r.to_bits());
        if fresh {
            return;
        }
        self.key = Some((map_type.to_string(), r.to_bits()));
        self.beacons.clear();
        if map_type == MAP_CROSS {
            let w = r * CROSS_ARM_RATIO;
            for (x, y) in [(w, r), (r, w)] {
                for (sx, sy) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                    self.beacons.push(Vec2::new(x * sx, y * sy));
                }
            }
            for (sx, sy) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                self.beacons.push(Vec2::new(w * sx, w * sy));
            }
            return;
        }
        for i in 0..16 {
            let dir = unit(i as f32 / 16.0 * TAU);
            let reach = if map_type == MAP_DIAMOND {
                r * DIAMOND_EXTENT_RATIO / (dir.x.abs() + dir.y.abs()).max(1e-4)
            } else {
                r
            };
            self.beacons.push(dir * reach);
        }
        if map_type == MAP_DONUT {
            for i in 0..8 {
                self.beacons
                    .push(unit(i as f32 / 8.0 * TAU) * (r * DONUT_INNER_RATIO));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        alpha_batch: &mut SdfBatch,
        add_batch: &mut SdfBatch,
        map_type: &str,
        room_radius: f32,
        seed: u64,
        view_w: f32,
        view_h: f32,
        shake: Vec2,
        motion_t: f32,
        rim_pulse: f32,
    ) {
        self.draw_cam(
            alpha_batch,
            add_batch,
            map_type,
            0,
            room_radius,
            seed,
            Vec2::ZERO,
            view_w,
            view_h,
            shake,
            motion_t,
            rim_pulse,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_cam(
        &mut self,
        alpha_batch: &mut SdfBatch,
        _add_batch: &mut SdfBatch,
        map_type: &str,
        sector: i32,
        room_radius: f32,
        seed: u64,
        cam_world: Vec2,
        view_w: f32,
        view_h: f32,
        shake: Vec2,
        motion_t: f32,
        rim_pulse: f32,
    ) {
        self.rebuild(map_type, room_radius);
        let (cx, cy) = to_iso_cam(Vec2::ZERO, cam_world, view_w, view_h, shake);
        let accent = self.mood.unwrap_or_else(|| arena_accent(map_type, sector));
        let shape = match map_type {
            MAP_DONUT => 1.0,
            MAP_CROSS => 2.0,
            MAP_DIAMOND => 3.0,
            _ => 0.0,
        };
        alpha_batch.arena_floor(
            [cx, cy],
            [
                room_radius * SQRT_2 * ISO_SCALE_X,
                room_radius * SQRT_2 * ISO_SCALE_Y,
            ],
            shape,
            motion_t,
            rim_pulse,
            (seed % 997) as f32 / 997.0,
            linear_rgba(accent, 255, 1.0),
        );

        // Beacons go into the alpha layer so ships pass in front of them.
        let lamp = mix_rgb(accent, [255, 255, 255], 0.45);
        for (i, &bp) in self.beacons.iter().enumerate() {
            let (x, y) = to_iso_cam(bp, cam_world, view_w, view_h, shake);
            let blink = 0.5 + 0.5 * (motion_t * 1.6 + i as f32 * 0.63).sin();
            alpha_batch.glow(x, y, 15.0, 1.8, linear_rgba_f(accent, 0.22 + 0.18 * blink, 1.2));
            alpha_batch.circle(x, y, 2.8, linear_rgba_f(lamp, 0.6 + 0.4 * blink, 1.5));
        }
    }
}
