//! Normalized `(-1..+1)` coordinate adapter over PLOUTO's bottom-up [`SdfBatch`].

use std::f32::consts::TAU;

use crate::render::sdf::{linear_rgba_f, mix_rgb, SdfBatch};

pub const CORE_WHITE: [u8; 3] = [255, 250, 232];
pub const BACK_SLATE: [u8; 3] = [11, 20, 34];

/// Lightweight geometry builder operating in icon-local `[-1, +1]` coordinates.
pub struct IconCanvas<'a> {
    pub alpha: &'a mut SdfBatch,
    pub add: &'a mut SdfBatch,
    pub cx: f32,
    pub cy: f32,
    pub r: f32,
    pub col: [u8; 3],
    pub opacity: f32,
    pub time: f32,
    pub reduce_motion: bool,
}

impl<'a> IconCanvas<'a> {
    #[inline]
    pub fn pt(&self, nx: f32, ny: f32) -> [f32; 2] {
        [self.cx + nx * self.r, self.cy + ny * self.r]
    }

    #[inline]
    pub fn rgba(&self, rgb: [u8; 3], a: f32, hdr: f32) -> [f32; 4] {
        linear_rgba_f(rgb, (a * self.opacity).clamp(0.0, 1.0), hdr)
    }

    pub fn backdrop_glow(&mut self, factor: f32, a: f32) {
        self.add.glow(
            self.cx,
            self.cy,
            self.r * factor,
            1.7,
            self.rgba(self.col, a, 1.35),
        );
    }

    #[inline]
    pub fn circle(&mut self, x: f32, y: f32, rad: f32, rgb: [u8; 3], a: f32) {
        let p = self.pt(x, y);
        self.alpha
            .circle(p[0], p[1], (rad * self.r).max(0.8), self.rgba(rgb, a, 1.0));
    }

    #[inline]
    pub fn ring(&mut self, x: f32, y: f32, rad: f32, w: f32, rgb: [u8; 3], a: f32) {
        let p = self.pt(x, y);
        let rr = (rad * self.r).max(0.6);
        self.alpha.ring(
            p[0],
            p[1],
            rr,
            rr,
            (w * self.r).max(0.9),
            self.rgba(rgb, a, 1.0),
        );
    }

    #[inline]
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, rgb: [u8; 3], a: f32) {
        let p0 = self.pt(x0, y0);
        let p1 = self.pt(x1, y1);
        self.alpha.line(
            p0[0],
            p0[1],
            p1[0],
            p1[1],
            (w * self.r).max(0.95),
            self.rgba(rgb, a, 1.0),
        );
    }

    #[inline]
    pub fn add_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, rgb: [u8; 3], a: f32) {
        let p0 = self.pt(x0, y0);
        let p1 = self.pt(x1, y1);
        self.add.line(
            p0[0],
            p0[1],
            p1[0],
            p1[1],
            (w * self.r).max(0.95),
            self.rgba(rgb, a, 1.4),
        );
    }

    #[inline]
    pub fn rrect(&mut self, x: f32, y: f32, w: f32, h: f32, corner: f32, rgb: [u8; 3], a: f32) {
        let p = self.pt(x, y);
        self.alpha.rrect(
            p[0],
            p[1],
            w * 0.5 * self.r,
            h * 0.5 * self.r,
            0.0,
            corner * self.r,
            self.rgba(rgb, a, 1.0),
        );
    }

    #[inline]
    pub fn rrect_outline(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        corner: f32,
        stroke: f32,
        rgb: [u8; 3],
        a: f32,
    ) {
        let p = self.pt(x, y);
        let hw = w * 0.5 * self.r;
        let hh = h * 0.5 * self.r;
        self.alpha.panel_outline(
            p[0] - hw,
            p[1] - hh,
            hw * 2.0,
            hh * 2.0,
            corner * self.r,
            (stroke * self.r).max(0.9),
            self.rgba(rgb, a, 1.0),
        );
    }

    pub fn poly_filled_stroked(
        &mut self,
        pts: &[[f32; 2]],
        fill: Option<([u8; 3], f32)>,
        stroke: Option<([u8; 3], f32, f32)>,
    ) {
        let mapped: Vec<[f32; 2]> = pts.iter().map(|p| self.pt(p[0], p[1])).collect();
        if let Some((rgb, a)) = fill {
            self.alpha.polygon(&mapped, self.rgba(rgb, a, 1.0));
        }
        if let Some((rgb, w, a)) = stroke {
            self.alpha
                .polyline_closed(&mapped, (w * self.r).max(0.9), self.rgba(rgb, a, 1.0));
        }
    }

    pub fn polyline(&mut self, pts: &[[f32; 2]], w: f32, closed: bool, rgb: [u8; 3], a: f32) {
        let mapped: Vec<[f32; 2]> = pts.iter().map(|p| self.pt(p[0], p[1])).collect();
        if closed {
            self.alpha
                .polyline_closed(&mapped, (w * self.r).max(0.9), self.rgba(rgb, a, 1.0));
        } else {
            for pair in mapped.windows(2) {
                self.alpha.line(
                    pair[0][0],
                    pair[0][1],
                    pair[1][0],
                    pair[1][1],
                    (w * self.r).max(0.9),
                    self.rgba(rgb, a, 1.0),
                );
            }
        }
    }

    #[inline]
    pub fn arc(
        &mut self,
        x: f32,
        y: f32,
        rad: f32,
        a0: f32,
        a1: f32,
        w: f32,
        rgb: [u8; 3],
        a: f32,
    ) {
        let p = self.pt(x, y);
        self.alpha.arc(
            p[0],
            p[1],
            (rad * self.r).max(0.5),
            (w * self.r).max(0.9),
            a0,
            a1 - a0,
            self.rgba(rgb, a, 1.0),
        );
    }

    #[inline]
    pub fn sector(&mut self, x: f32, y: f32, rad: f32, a0: f32, a1: f32, rgb: [u8; 3], a: f32) {
        let p = self.pt(x, y);
        self.alpha.sector(
            p[0],
            p[1],
            (rad * self.r).max(0.5),
            a0,
            a1 - a0,
            1.0,
            self.rgba(rgb, a, 1.0),
        );
    }

    pub fn regular_poly_pts(n: usize, rad: f32, rot: f32) -> Vec<[f32; 2]> {
        (0..n)
            .map(|i| {
                let a = rot + TAU * i as f32 / n as f32;
                [a.cos() * rad, a.sin() * rad]
            })
            .collect()
    }

    pub fn star_poly_pts(points: usize, outer: f32, inner: f32, rot: f32) -> Vec<[f32; 2]> {
        (0..(points * 2))
            .map(|i| {
                let a = rot + TAU * i as f32 / (points * 2) as f32;
                let rr = if i % 2 == 0 { outer } else { inner };
                [a.cos() * rr, a.sin() * rr]
            })
            .collect()
    }

    #[inline]
    pub fn core_tint(&self, t: f32) -> [u8; 3] {
        mix_rgb(self.col, CORE_WHITE, t)
    }
}
