use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SdfInstance {
    pub p0: [f32; 2],
    pub p1: [f32; 2],
    pub params: [f32; 4],
    pub color: [f32; 4],
    pub kind: u32,
    pub _pad: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct ScreenUniform {
    pub resolution: [f32; 2],
    pub _pad: [f32; 2],
}

const SRGB_TO_LINEAR_LUT: [f32; 256] = [
    0.000000000e+00, 3.035269835e-04, 6.070539671e-04, 9.105809506e-04, 1.214107934e-03, 1.517634918e-03,
    1.821161901e-03, 2.124688885e-03, 2.428215868e-03, 2.731742852e-03, 3.035269835e-03, 3.346535764e-03,
    3.676507324e-03, 4.024717018e-03, 4.391442037e-03, 4.776953481e-03, 5.181516702e-03, 5.605391624e-03,
    6.048833023e-03, 6.512090793e-03, 6.995410187e-03, 7.499032043e-03, 8.023192985e-03, 8.568125618e-03,
    9.134058702e-03, 9.721217320e-03, 1.032982303e-02, 1.096009401e-02, 1.161224518e-02, 1.228648836e-02,
    1.298303234e-02, 1.370208305e-02, 1.444384360e-02, 1.520851442e-02, 1.599629337e-02, 1.680737575e-02,
    1.764195449e-02, 1.850022013e-02, 1.938236096e-02, 2.028856306e-02, 2.121901038e-02, 2.217388479e-02,
    2.315336618e-02, 2.415763245e-02, 2.518685963e-02, 2.624122189e-02, 2.732089164e-02, 2.842603950e-02,
    2.955683444e-02, 3.071344373e-02, 3.189603307e-02, 3.310476657e-02, 3.433980681e-02, 3.560131488e-02,
    3.688945040e-02, 3.820437160e-02, 3.954623528e-02, 4.091519691e-02, 4.231141062e-02, 4.373502926e-02,
    4.518620439e-02, 4.666508634e-02, 4.817182423e-02, 4.970656598e-02, 5.126945837e-02, 5.286064702e-02,
    5.448027644e-02, 5.612849005e-02, 5.780543019e-02, 5.951123816e-02, 6.124605423e-02, 6.301001765e-02,
    6.480326669e-02, 6.662593864e-02, 6.847816984e-02, 7.036009570e-02, 7.227185068e-02, 7.421356838e-02,
    7.618538148e-02, 7.818742181e-02, 8.021982031e-02, 8.228270713e-02, 8.437621154e-02, 8.650046204e-02,
    8.865558629e-02, 9.084171118e-02, 9.305896285e-02, 9.530746663e-02, 9.758734714e-02, 9.989872825e-02,
    1.022417331e-01, 1.046164841e-01, 1.070231030e-01, 1.094617108e-01, 1.119324278e-01, 1.144353738e-01,
    1.169706678e-01, 1.195384280e-01, 1.221387722e-01, 1.247718176e-01, 1.274376804e-01, 1.301364767e-01,
    1.328683216e-01, 1.356333297e-01, 1.384316150e-01, 1.412632911e-01, 1.441284709e-01, 1.470272665e-01,
    1.499597898e-01, 1.529261520e-01, 1.559264637e-01, 1.589608351e-01, 1.620293756e-01, 1.651321945e-01,
    1.682694002e-01, 1.714411007e-01, 1.746474037e-01, 1.778884160e-01, 1.811642442e-01, 1.844749945e-01,
    1.878207723e-01, 1.912016827e-01, 1.946178304e-01, 1.980693196e-01, 2.015562538e-01, 2.050787364e-01,
    2.086368701e-01, 2.122307574e-01, 2.158605001e-01, 2.195261997e-01, 2.232279573e-01, 2.269658735e-01,
    2.307400485e-01, 2.345505822e-01, 2.383975738e-01, 2.422811225e-01, 2.462013267e-01, 2.501582847e-01,
    2.541520943e-01, 2.581828529e-01, 2.622506575e-01, 2.663556048e-01, 2.704977910e-01, 2.746773121e-01,
    2.788942635e-01, 2.831487404e-01, 2.874408377e-01, 2.917706498e-01, 2.961382708e-01, 3.005437944e-01,
    3.049873141e-01, 3.094689228e-01, 3.139887134e-01, 3.185467781e-01, 3.231432091e-01, 3.277780981e-01,
    3.324515363e-01, 3.371636150e-01, 3.419144249e-01, 3.467040564e-01, 3.515325995e-01, 3.564001441e-01,
    3.613067798e-01, 3.662525956e-01, 3.712376805e-01, 3.762621230e-01, 3.813260114e-01, 3.864294338e-01,
    3.915724777e-01, 3.967552307e-01, 4.019777798e-01, 4.072402119e-01, 4.125426135e-01, 4.178850708e-01,
    4.232676700e-01, 4.286904966e-01, 4.341536362e-01, 4.396571738e-01, 4.452011945e-01, 4.507857828e-01,
    4.564110232e-01, 4.620769997e-01, 4.677837961e-01, 4.735314961e-01, 4.793201831e-01, 4.851499401e-01,
    4.910208498e-01, 4.969329951e-01, 5.028864580e-01, 5.088813209e-01, 5.149176654e-01, 5.209955732e-01,
    5.271151257e-01, 5.332764040e-01, 5.394794890e-01, 5.457244614e-01, 5.520114015e-01, 5.583403896e-01,
    5.647115057e-01, 5.711248295e-01, 5.775804404e-01, 5.840784179e-01, 5.906188409e-01, 5.972017884e-01,
    6.038273389e-01, 6.104955708e-01, 6.172065624e-01, 6.239603917e-01, 6.307571363e-01, 6.375968740e-01,
    6.444796820e-01, 6.514056374e-01, 6.583748173e-01, 6.653872983e-01, 6.724431570e-01, 6.795424696e-01,
    6.866853124e-01, 6.938717613e-01, 7.011018919e-01, 7.083757799e-01, 7.156935005e-01, 7.230551289e-01,
    7.304607401e-01, 7.379104088e-01, 7.454042095e-01, 7.529422168e-01, 7.605245047e-01, 7.681511472e-01,
    7.758222183e-01, 7.835377915e-01, 7.912979403e-01, 7.991027380e-01, 8.069522577e-01, 8.148465722e-01,
    8.227857544e-01, 8.307698768e-01, 8.387990117e-01, 8.468732315e-01, 8.549926081e-01, 8.631572135e-01,
    8.713671192e-01, 8.796223969e-01, 8.879231179e-01, 8.962693534e-01, 9.046611744e-01, 9.130986518e-01,
    9.215818563e-01, 9.301108584e-01, 9.386857285e-01, 9.473065367e-01, 9.559733532e-01, 9.646862479e-01,
    9.734452904e-01, 9.822505503e-01, 9.911020971e-01, 1.000000000e+00,
];

/// Convert sRGB channel byte `0..255` into linear optical brightness for HDR pipeline.
#[inline]
pub fn srgb_ch_to_linear(c: u8) -> f32 {
    SRGB_TO_LINEAR_LUT[c as usize]
}

/// Pack sRGB RGB + alpha byte `0..255` into linear RGBA with optional HDR emission multiplier.
#[inline]
pub fn linear_rgba(rgb: [u8; 3], alpha_u8: u8, hdr_boost: f32) -> [f32; 4] {
    [
        srgb_ch_to_linear(rgb[0]) * hdr_boost,
        srgb_ch_to_linear(rgb[1]) * hdr_boost,
        srgb_ch_to_linear(rgb[2]) * hdr_boost,
        (alpha_u8 as f32) / 255.0,
    ]
}

#[inline]
pub fn linear_rgba_f(rgb: [u8; 3], alpha01: f32, hdr_boost: f32) -> [f32; 4] {
    [
        srgb_ch_to_linear(rgb[0]) * hdr_boost,
        srgb_ch_to_linear(rgb[1]) * hdr_boost,
        srgb_ch_to_linear(rgb[2]) * hdr_boost,
        alpha01.clamp(0.0, 1.0),
    ]
}

/// Mix two RGB colors by `t` in `0..1`.
#[inline]
pub fn mix_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let k = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * k).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * k).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * k).round() as u8,
    ]
}

/// Accumulates GPU 2D SDF primitives for one render layer.
#[derive(Default, Clone)]
pub struct SdfBatch {
    pub instances: Vec<SdfInstance>,
}

impl SdfBatch {
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            instances: Vec::with_capacity(cap),
        }
    }

    #[inline]
    pub fn clear(&mut self) {
        self.instances.clear();
    }

    /// Scales all accumulated primitives around a screen-space anchor.
    /// Used to render the Android combat scene in density-aware pixels while
    /// leaving separately drawn HUD controls at their existing dp sizes.
    pub fn scale_about_center(&mut self, center: [f32; 2], scale: f32) {
        if !scale.is_finite() || scale <= 0.0 || (scale - 1.0).abs() < 1e-4 {
            return;
        }

        let scale_point = |point: &mut [f32; 2]| {
            point[0] = center[0] + (point[0] - center[0]) * scale;
            point[1] = center[1] + (point[1] - center[1]) * scale;
        };

        for instance in &mut self.instances {
            match instance.kind {
                0 => {
                    scale_point(&mut instance.p0);
                    instance.p1[0] *= scale;
                    instance.p1[1] *= scale;
                    instance.params[1] *= scale;
                }
                1 => {
                    scale_point(&mut instance.p0);
                    scale_point(&mut instance.p1);
                    instance.params[0] *= scale;
                }
                2 => {
                    scale_point(&mut instance.p0);
                    instance.p1[0] *= scale;
                    instance.p1[1] *= scale;
                    instance.params[1] *= scale;
                    instance.params[2] *= scale;
                }
                3 => {
                    scale_point(&mut instance.p0);
                    instance.p1[0] *= scale;
                    instance.p1[1] *= scale;
                }
                4 => {
                    scale_point(&mut instance.p0);
                    scale_point(&mut instance.p1);
                    let mut third = [instance.params[0], instance.params[1]];
                    scale_point(&mut third);
                    instance.params[0] = third[0];
                    instance.params[1] = third[1];
                }
                6 | 7 => {
                    scale_point(&mut instance.p0);
                    instance.p1[0] *= scale;
                    instance.p1[1] *= scale;
                }
                12 | 13 => {
                    scale_point(&mut instance.p0);
                    scale_point(&mut instance.p1);
                    instance.params[3] *= scale;
                }
                14 => {
                    scale_point(&mut instance.p0);
                    scale_point(&mut instance.p1);
                    instance.params[2] *= scale;
                }
                // Remaining effect materials are centred quads.
                kind if kind >= 10 => {
                    scale_point(&mut instance.p0);
                    instance.p1[0] *= scale;
                    instance.p1[1] *= scale;
                }
                // The sky fills the view; only the floor cut-out follows the scene.
                5 => {
                    scale_point(&mut instance.p1);
                    instance.color[3] *= scale;
                }
                _ => {}
            }
        }
    }

    /// Full-view sky with nebula, stars and planet. `cam_iso` is the camera offset in screen px.
    /// `round_floor` is the centre and x radius of a circular floor that hides the sky behind it.
    pub fn sky(
        &mut self,
        cam_iso: [f32; 2],
        time: f32,
        combat: f32,
        stars: bool,
        planet_size: f32,
        round_floor: Option<([f32; 2], f32)>,
        tint: [f32; 4],
    ) {
        let (center, radius) = round_floor.unwrap_or(([0.0; 2], 0.0));
        self.instances.push(SdfInstance {
            p0: cam_iso,
            p1: center,
            params: [time, combat, if stars { 1.0 } else { 0.0 }, planet_size],
            color: [tint[0], tint[1], tint[2], radius],
            kind: 5,
            _pad: [0; 3],
        });
    }

    /// Darkens the view outside an ellipse, fading in from its edge.
    pub fn darkness(&mut self, center: [f32; 2], radii: [f32; 2], strength: f32) {
        self.instances.push(SdfInstance {
            p0: center,
            p1: radii,
            params: [0.0; 4],
            color: [0.0, 0.0, 0.0, strength],
            kind: 7,
            _pad: [0; 3],
        });
    }

    /// Arena floor material. `shape`: 0 circle, 1 donut, 2 cross, 3 diamond.
    #[allow(clippy::too_many_arguments)]
    pub fn arena_floor(
        &mut self,
        center: [f32; 2],
        radii: [f32; 2],
        shape: f32,
        time: f32,
        rim_pulse: f32,
        seed: f32,
        accent: [f32; 4],
    ) {
        self.instances.push(SdfInstance {
            p0: center,
            p1: radii,
            params: [time, shape, rim_pulse, seed],
            color: accent,
            kind: 6,
            _pad: [0; 3],
        });
    }

    #[inline]
    pub fn circle(&mut self, x: f32, y: f32, r: f32, color: [f32; 4]) {
        self.ellipse(x, y, r, r, 0.0, color);
    }

    #[inline]
    pub fn ellipse(&mut self, x: f32, y: f32, rx: f32, ry: f32, rot_rad: f32, color: [f32; 4]) {
        if rx <= 0.05 || ry <= 0.05 || color[3] <= 0.001 {
            return;
        }
        self.instances.push(SdfInstance {
            p0: [x, y],
            p1: [rx, ry],
            params: [rot_rad, 0.0, 0.75, 0.0],
            color,
            kind: 0,
            _pad: [0; 3],
        });
    }

    #[inline]
    pub fn ring(&mut self, x: f32, y: f32, rx: f32, ry: f32, stroke: f32, color: [f32; 4]) {
        if rx <= 0.1 || ry <= 0.1 || stroke <= 0.05 || color[3] <= 0.001 {
            return;
        }
        self.instances.push(SdfInstance {
            p0: [x, y],
            p1: [rx, ry],
            params: [0.0, stroke, 0.8, 0.0],
            color,
            kind: 0,
            _pad: [0; 3],
        });
    }

    /// Soft radial HDR glow halo matching `glow.py` falloff exponent.
    #[inline]
    pub fn glow(&mut self, x: f32, y: f32, r: f32, falloff_pow: f32, color: [f32; 4]) {
        if r <= 0.5 || color[3] <= 0.001 {
            return;
        }
        self.instances.push(SdfInstance {
            p0: [x, y],
            p1: [r, r],
            params: [0.0, 0.0, falloff_pow.max(1.1), 0.0],
            color,
            kind: 0,
            _pad: [0; 3],
        });
    }

    #[inline]
    pub fn ellipse_glow(
        &mut self,
        x: f32,
        y: f32,
        rx: f32,
        ry: f32,
        falloff_pow: f32,
        color: [f32; 4],
    ) {
        if rx <= 0.5 || ry <= 0.5 || color[3] <= 0.001 {
            return;
        }
        self.instances.push(SdfInstance {
            p0: [x, y],
            p1: [rx, ry],
            params: [0.0, 0.0, falloff_pow.max(1.1), 0.0],
            color,
            kind: 0,
            _pad: [0; 3],
        });
    }

    #[inline]
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, thickness: f32, color: [f32; 4]) {
        if thickness <= 0.05 || color[3] <= 0.001 {
            return;
        }
        self.instances.push(SdfInstance {
            p0: [x0, y0],
            p1: [x1, y1],
            params: [thickness * 0.5, 0.8, 0.0, 0.0],
            color,
            kind: 1,
            _pad: [0; 3],
        });
    }

    /// Filled bottom-left anchored axis-aligned rectangle.
    #[inline]
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        self.rrect(x + w * 0.5, y + h * 0.5, w * 0.5, h * 0.5, 0.0, 0.0, color);
    }

    /// Filled or stroked rounded rect centered at `(cx, cy)` with half-sizes `(hw, hh)`.
    #[inline]
    pub fn rrect(
        &mut self,
        cx: f32,
        cy: f32,
        hw: f32,
        hh: f32,
        rot_rad: f32,
        corner_r: f32,
        color: [f32; 4],
    ) {
        if hw <= 0.05 || hh <= 0.05 || color[3] <= 0.001 {
            return;
        }
        self.instances.push(SdfInstance {
            p0: [cx, cy],
            p1: [hw, hh],
            params: [rot_rad, corner_r, 0.0, 0.8],
            color,
            kind: 2,
            _pad: [0; 3],
        });
    }

    /// Bottom-left anchored rounded rectangle.
    #[inline]
    pub fn panel(&mut self, x: f32, y: f32, w: f32, h: f32, corner_r: f32, color: [f32; 4]) {
        self.rrect(
            x + w * 0.5,
            y + h * 0.5,
            w * 0.5,
            h * 0.5,
            0.0,
            corner_r,
            color,
        );
    }

    /// Bottom-left anchored stroked rounded rectangle border.
    #[inline]
    pub fn panel_outline(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        corner_r: f32,
        stroke: f32,
        color: [f32; 4],
    ) {
        if w <= 0.1 || h <= 0.1 || stroke <= 0.05 || color[3] <= 0.001 {
            return;
        }
        self.instances.push(SdfInstance {
            p0: [x + w * 0.5, y + h * 0.5],
            p1: [w * 0.5, h * 0.5],
            params: [0.0, corner_r, stroke, 0.8],
            color,
            kind: 2,
            _pad: [0; 3],
        });
    }

    #[inline]
    pub fn arc(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        thickness: f32,
        start_rad: f32,
        sweep_rad: f32,
        color: [f32; 4],
    ) {
        self.arc_aspect(cx, cy, radius, thickness, start_rad, sweep_rad, 1.0, color);
    }

    #[inline]
    pub fn arc_aspect(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        thickness: f32,
        start_rad: f32,
        sweep_rad: f32,
        aspect_y: f32,
        color: [f32; 4],
    ) {
        if radius <= 0.2 || thickness <= 0.05 || sweep_rad.abs() <= 1e-4 || color[3] <= 0.001 {
            return;
        }
        self.instances.push(SdfInstance {
            p0: [cx, cy],
            p1: [radius, thickness * 0.5],
            params: [start_rad, sweep_rad, 0.0, aspect_y],
            color,
            kind: 3,
            _pad: [0; 3],
        });
    }

    #[inline]
    pub fn sector(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        start_rad: f32,
        sweep_rad: f32,
        aspect_y: f32,
        color: [f32; 4],
    ) {
        if radius <= 0.2 || sweep_rad.abs() <= 1e-4 || color[3] <= 0.001 {
            return;
        }
        self.instances.push(SdfInstance {
            p0: [cx, cy],
            p1: [radius, 1.0],
            params: [start_rad, sweep_rad, 1.0, aspect_y],
            color,
            kind: 3,
            _pad: [0; 3],
        });
    }

    #[inline]
    pub fn triangle(&mut self, a: [f32; 2], b: [f32; 2], c: [f32; 2], color: [f32; 4]) {
        if color[3] <= 0.001 {
            return;
        }
        let ab = [b[0] - a[0], b[1] - a[1]];
        let ac = [c[0] - a[0], c[1] - a[1]];
        let area_twice = ab[0] * ac[1] - ab[1] * ac[0];
        if !area_twice.is_finite() || area_twice.abs() <= 1e-3 {
            return;
        }
        self.instances.push(SdfInstance {
            p0: a,
            p1: b,
            params: [c[0], c[1], 0.75, 0.0],
            color,
            kind: 4,
            _pad: [0; 3],
        });
    }

    #[inline]
    pub fn quad(&mut self, a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2], color: [f32; 4]) {
        self.triangle(a, b, c, color);
        self.triangle(a, c, d, color);
    }

    /// Filled convex polygon using triangle fan around centroid/first vertex.
    pub fn polygon(&mut self, pts: &[[f32; 2]], color: [f32; 4]) {
        if pts.len() < 3 || color[3] <= 0.001 {
            return;
        }
        for i in 1..pts.len() - 1 {
            self.triangle(pts[0], pts[i], pts[i + 1], color);
        }
    }

    pub fn polyline_closed(&mut self, pts: &[[f32; 2]], thickness: f32, color: [f32; 4]) {
        if pts.len() < 2 {
            return;
        }
        for i in 0..pts.len() {
            let a = pts[i];
            let b = pts[(i + 1) % pts.len()];
            self.line(a[0], a[1], b[0], b[1], thickness, color);
        }
    }
}

pub struct SdfRenderer {
    uniform_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    hdr_alpha_pipeline: wgpu::RenderPipeline,
    hdr_add_pipeline: wgpu::RenderPipeline,
    ui_alpha_pipeline: wgpu::RenderPipeline,
    ui_add_pipeline: wgpu::RenderPipeline,
    instance_buf: wgpu::Buffer,
    instance_cap: usize,
    last_resolution: (u32, u32),
}

impl SdfRenderer {
    pub fn new(
        device: &wgpu::Device,
        hdr_format: wgpu::TextureFormat,
        ui_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sdf_shader"),
            source: wgpu::ShaderSource::Wgsl(concat!(include_str!("sdf_shader.wgsl"), "\n", include_str!("vfx.wgsl")).into()),
        });

        let uniform = ScreenUniform {
            resolution: [width.max(1) as f32, height.max(1) as f32],
            _pad: [0.0; 2],
        };
        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sdf_screen_uniform"),
            size: std::mem::size_of::<ScreenUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let _ = uniform;

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sdf_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sdf_bg"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            }],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sdf_layout"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });

        let inst_attrs = [
            wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x2,
            },
            wgpu::VertexAttribute {
                offset: 8,
                shader_location: 1,
                format: wgpu::VertexFormat::Float32x2,
            },
            wgpu::VertexAttribute {
                offset: 16,
                shader_location: 2,
                format: wgpu::VertexFormat::Float32x4,
            },
            wgpu::VertexAttribute {
                offset: 32,
                shader_location: 3,
                format: wgpu::VertexFormat::Float32x4,
            },
            wgpu::VertexAttribute {
                offset: 48,
                shader_location: 4,
                format: wgpu::VertexFormat::Uint32,
            },
        ];

        let make_pipeline = |label: &str, format: wgpu::TextureFormat, blend: wgpu::BlendState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    buffers: &[wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<SdfInstance>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &inst_attrs,
                    }],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let additive_blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::OVER,
        };

        let hdr_alpha_pipeline = make_pipeline(
            "sdf_hdr_alpha",
            hdr_format,
            wgpu::BlendState::ALPHA_BLENDING,
        );
        let hdr_add_pipeline = make_pipeline("sdf_hdr_add", hdr_format, additive_blend);
        let ui_alpha_pipeline =
            make_pipeline("sdf_ui_alpha", ui_format, wgpu::BlendState::ALPHA_BLENDING);
        let ui_add_pipeline = make_pipeline("sdf_ui_add", ui_format, additive_blend);

        let initial_cap = 16_384;
        let instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sdf_instances"),
            size: (initial_cap * std::mem::size_of::<SdfInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            uniform_buf,
            bind_group,
            hdr_alpha_pipeline,
            hdr_add_pipeline,
            ui_alpha_pipeline,
            ui_add_pipeline,
            instance_buf,
            instance_cap: initial_cap,
            last_resolution: (0, 0),
        }
    }

    pub fn upload_and_draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        hdr_view: &wgpu::TextureView,
        hdr_alpha: &SdfBatch,
        hdr_add: &SdfBatch,
        encoder: &mut wgpu::CommandEncoder,
        clear_hdr: Option<wgpu::Color>,
    ) -> (usize, usize) {
        self.upload_resolution(queue, width, height);
        let a_len = hdr_alpha.instances.len();
        let b_len = hdr_add.instances.len();
        let total = a_len + b_len;
        if total == 0 && clear_hdr.is_none() {
            return (0, 0);
        }
        self.ensure_capacity(device, total);
        if a_len > 0 {
            queue.write_buffer(
                &self.instance_buf,
                0,
                bytemuck::cast_slice(&hdr_alpha.instances),
            );
        }
        if b_len > 0 {
            let offset = (a_len * std::mem::size_of::<SdfInstance>()) as u64;
            queue.write_buffer(
                &self.instance_buf,
                offset,
                bytemuck::cast_slice(&hdr_add.instances),
            );
        }

        let load = match clear_hdr {
            Some(c) => wgpu::LoadOp::Clear(c),
            None => wgpu::LoadOp::Load,
        };
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sdf_hdr_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: hdr_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
        });
        if a_len > 0 {
            rpass.set_pipeline(&self.hdr_alpha_pipeline);
            rpass.set_bind_group(0, &self.bind_group, &[]);
            rpass.set_vertex_buffer(0, self.instance_buf.slice(..));
            rpass.draw(0..6, 0..a_len as u32);
        }
        if b_len > 0 {
            rpass.set_pipeline(&self.hdr_add_pipeline);
            rpass.set_bind_group(0, &self.bind_group, &[]);
            rpass.set_vertex_buffer(0, self.instance_buf.slice(..));
            rpass.draw(0..6, (a_len as u32)..((a_len + b_len) as u32));
        }
        (0, a_len + b_len)
    }

    pub fn draw_ui_pass<'a>(
        &'a mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        ui_view: &wgpu::TextureView,
        ui_alpha: &SdfBatch,
        ui_add: &SdfBatch,
        encoder: &mut wgpu::CommandEncoder,
    ) {
        self.upload_resolution(queue, width, height);
        let a_len = ui_alpha.instances.len();
        let b_len = ui_add.instances.len();
        let total = a_len + b_len;
        if total == 0 {
            return;
        }
        self.ensure_capacity(device, total);
        if a_len > 0 {
            queue.write_buffer(
                &self.instance_buf,
                0,
                bytemuck::cast_slice(&ui_alpha.instances),
            );
        }
        if b_len > 0 {
            let offset = (a_len * std::mem::size_of::<SdfInstance>()) as u64;
            queue.write_buffer(
                &self.instance_buf,
                offset,
                bytemuck::cast_slice(&ui_add.instances),
            );
        }
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sdf_ui_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: ui_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
        });
        if a_len > 0 {
            rpass.set_pipeline(&self.ui_alpha_pipeline);
            rpass.set_bind_group(0, &self.bind_group, &[]);
            rpass.set_vertex_buffer(0, self.instance_buf.slice(..));
            rpass.draw(0..6, 0..a_len as u32);
        }
        if b_len > 0 {
            rpass.set_pipeline(&self.ui_add_pipeline);
            rpass.set_bind_group(0, &self.bind_group, &[]);
            rpass.set_vertex_buffer(0, self.instance_buf.slice(..));
            rpass.draw(0..6, (a_len as u32)..((a_len + b_len) as u32));
        }
    }

    /// Wait: two separate instance buffers (or sub-ranges in one combined buffer per frame!)
    /// prevent overwrite between HDR pass and UI pass when submitted in the same CommandEncoder!
    pub fn draw_combined_world_and_ui(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        hdr_view: &wgpu::TextureView,
        ui_view: &wgpu::TextureView,
        hdr_alpha: &SdfBatch,
        hdr_add: &SdfBatch,
        ui_alpha: &SdfBatch,
        ui_add: &SdfBatch,
        encoder_world: &mut wgpu::CommandEncoder,
        encoder_ui: &mut wgpu::CommandEncoder,
        clear_hdr: wgpu::Color,
    ) {
        self.upload_resolution(queue, width, height);
        let h_a = hdr_alpha.instances.len();
        let h_b = hdr_add.instances.len();
        let u_a = ui_alpha.instances.len();
        let u_b = ui_add.instances.len();
        let total = h_a + h_b + u_a + u_b;
        self.ensure_capacity(device, total.max(1));

        let stride = std::mem::size_of::<SdfInstance>();
        if h_a > 0 {
            queue.write_buffer(
                &self.instance_buf,
                0,
                bytemuck::cast_slice(&hdr_alpha.instances),
            );
        }
        if h_b > 0 {
            queue.write_buffer(
                &self.instance_buf,
                (h_a * stride) as u64,
                bytemuck::cast_slice(&hdr_add.instances),
            );
        }
        if u_a > 0 {
            queue.write_buffer(
                &self.instance_buf,
                ((h_a + h_b) * stride) as u64,
                bytemuck::cast_slice(&ui_alpha.instances),
            );
        }
        if u_b > 0 {
            queue.write_buffer(
                &self.instance_buf,
                ((h_a + h_b + u_a) * stride) as u64,
                bytemuck::cast_slice(&ui_add.instances),
            );
        }

        {
            let mut rpass = encoder_world.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sdf_hdr_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: hdr_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear_hdr),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            rpass.set_bind_group(0, &self.bind_group, &[]);
            rpass.set_vertex_buffer(0, self.instance_buf.slice(..));
            if h_a > 0 {
                rpass.set_pipeline(&self.hdr_alpha_pipeline);
                rpass.draw(0..6, 0..h_a as u32);
            }
            if h_b > 0 {
                rpass.set_pipeline(&self.hdr_add_pipeline);
                rpass.draw(0..6, (h_a as u32)..((h_a + h_b) as u32));
            }
        }

        if u_a + u_b > 0 {
            let mut rpass = encoder_ui.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sdf_ui_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: ui_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            rpass.set_bind_group(0, &self.bind_group, &[]);
            rpass.set_vertex_buffer(0, self.instance_buf.slice(..));
            let base = (h_a + h_b) as u32;
            if u_a > 0 {
                rpass.set_pipeline(&self.ui_alpha_pipeline);
                rpass.draw(0..6, base..(base + u_a as u32));
            }
            if u_b > 0 {
                rpass.set_pipeline(&self.ui_add_pipeline);
                rpass.draw(0..6, (base + u_a as u32)..(base + (u_a + u_b) as u32));
            }
        }
    }

    /// Encode ONLY the HDR world pass assuming `queue.write_buffer` already populated `[0..h_a+h_b]`
    /// and then UI pass reads `[h_a+h_b..]` cleanly in the SAME `CommandEncoder`!
    pub fn record_world_pass(
        &self,
        hdr_view: &wgpu::TextureView,
        h_a: usize,
        h_b: usize,
        encoder: &mut wgpu::CommandEncoder,
        clear_hdr: wgpu::Color,
    ) {
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sdf_hdr_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: hdr_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear_hdr),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
        });
        rpass.set_bind_group(0, &self.bind_group, &[]);
        rpass.set_vertex_buffer(0, self.instance_buf.slice(..));
        if h_a > 0 {
            rpass.set_pipeline(&self.hdr_alpha_pipeline);
            rpass.draw(0..6, 0..h_a as u32);
        }
        if h_b > 0 {
            rpass.set_pipeline(&self.hdr_add_pipeline);
            rpass.draw(0..6, (h_a as u32)..((h_a + h_b) as u32));
        }
    }

    pub fn prepare_buffers(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        hdr_alpha: &SdfBatch,
        hdr_add: &SdfBatch,
        ui_alpha: &SdfBatch,
        ui_add: &SdfBatch,
    ) -> (usize, usize, usize, usize) {
        self.upload_resolution(queue, width, height);
        let h_a = hdr_alpha.instances.len();
        let h_b = hdr_add.instances.len();
        let u_a = ui_alpha.instances.len();
        let u_b = ui_add.instances.len();
        let total = h_a + h_b + u_a + u_b;
        self.ensure_capacity(device, total.max(1));
        let stride = std::mem::size_of::<SdfInstance>();
        if h_a > 0 {
            queue.write_buffer(
                &self.instance_buf,
                0,
                bytemuck::cast_slice(&hdr_alpha.instances),
            );
        }
        if h_b > 0 {
            queue.write_buffer(
                &self.instance_buf,
                (h_a * stride) as u64,
                bytemuck::cast_slice(&hdr_add.instances),
            );
        }
        if u_a > 0 {
            queue.write_buffer(
                &self.instance_buf,
                ((h_a + h_b) * stride) as u64,
                bytemuck::cast_slice(&ui_alpha.instances),
            );
        }
        if u_b > 0 {
            queue.write_buffer(
                &self.instance_buf,
                ((h_a + h_b + u_a) * stride) as u64,
                bytemuck::cast_slice(&ui_add.instances),
            );
        }
        (h_a, h_b, u_a, u_b)
    }

    pub fn record_ui_pass(
        &self,
        ui_view: &wgpu::TextureView,
        offset_base: usize,
        u_a: usize,
        u_b: usize,
        encoder: &mut wgpu::CommandEncoder,
    ) {
        if u_a + u_b == 0 {
            return;
        }
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sdf_ui_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: ui_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
        });
        rpass.set_bind_group(0, &self.bind_group, &[]);
        rpass.set_vertex_buffer(0, self.instance_buf.slice(..));
        let base = offset_base as u32;
        if u_a > 0 {
            rpass.set_pipeline(&self.ui_alpha_pipeline);
            rpass.draw(0..6, base..(base + u_a as u32));
        }
        if u_b > 0 {
            rpass.set_pipeline(&self.ui_add_pipeline);
            rpass.draw(0..6, (base + u_a as u32)..(base + (u_a + u_b) as u32));
        }
    }

    fn upload_resolution(&mut self, queue: &wgpu::Queue, width: u32, height: u32) {
        let key = (width.max(1), height.max(1));
        if key == self.last_resolution {
            return;
        }
        self.last_resolution = key;
        let uniform = ScreenUniform {
            resolution: [key.0 as f32, key.1 as f32],
            _pad: [0.0; 2],
        };
        queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&uniform));
    }

    fn ensure_capacity(&mut self, device: &wgpu::Device, needed: usize) {
        if needed <= self.instance_cap {
            return;
        }
        let next_cap = needed.next_power_of_two().max(16_384);
        self.instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sdf_instances"),
            size: (next_cap * std::mem::size_of::<SdfInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.instance_cap = next_cap;
    }
}
