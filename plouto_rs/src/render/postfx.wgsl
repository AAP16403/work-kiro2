struct PostFxUniform {
    resolution: vec2<f32>,
    texel_size: vec2<f32>,
    time: f32,
    fx_strength: f32,
    combat_intensity: f32,
    low_hp_danger: f32,
    boss_active: f32,
    reduce_motion: f32,
    hit_flash: f32,
    ultra_flash: f32,
    dash_pulse: f32,
    boost_pulse: f32,
    boss_flash: f32,
    fade_alpha: f32,
    threshold: f32,
    bloom_intensity: f32,
    is_srgb_output: f32,
    focus: f32,
    shocks: array<vec4<f32>, 4>,
};

@group(0) @binding(0)
var t_src: texture_2d<f32>;
@group(0) @binding(1)
var t_bloom: texture_2d<f32>;
@group(0) @binding(2)
var s_linear: sampler;
@group(0) @binding(3)
var<uniform> u_fx: PostFxUniform;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) vidx: u32) -> VsOut {
    // Big triangle covering clip space cleanly
    var pos = vec2<f32>(-1.0, -1.0);
    if (vidx == 1u) {
        pos = vec2<f32>(3.0, -1.0);
    } else if (vidx == 2u) {
        pos = vec2<f32>(-1.0, 3.0);
    }
    var out: VsOut;
    out.clip_pos = vec4<f32>(pos, 0.0, 1.0);
    // Texture UV: (0,0) top-left, (1,1) bottom-right in WGPU texture coords
    out.uv = vec2<f32>(pos.x * 0.5 + 0.5, 0.5 - pos.y * 0.5);
    return out;
}

@fragment
fn fs_bright_downsample(in: VsOut) -> @location(0) vec4<f32> {
    let ts = u_fx.texel_size;
    let c0 = textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>(-ts.x, -ts.y) * 0.5, 0.0).rgb;
    let c1 = textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>( ts.x, -ts.y) * 0.5, 0.0).rgb;
    let c2 = textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>(-ts.x,  ts.y) * 0.5, 0.0).rgb;
    let c3 = textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>( ts.x,  ts.y) * 0.5, 0.0).rgb;
    let col = (c0 + c1 + c2 + c3) * 0.25;

    let lum = max(col.r, max(col.g, col.b));
    let knee = u_fx.threshold * 0.35 + 1e-4;
    let soft = clamp(lum - (u_fx.threshold - knee), 0.0, 2.0 * knee);
    let rq = (soft * soft) / (4.0 * knee);
    let contrib = max(rq, lum - u_fx.threshold) / max(lum, 1e-4);
    return vec4<f32>(col * clamp(contrib, 0.0, 4.0), 1.0);
}

@fragment
fn fs_downsample(in: VsOut) -> @location(0) vec4<f32> {
    let ts = u_fx.texel_size;
    let c = textureSampleLevel(t_src, s_linear, in.uv, 0.0).rgb * 4.0;
    let a = textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>(-ts.x, -ts.y), 0.0).rgb;
    let b = textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>( ts.x, -ts.y), 0.0).rgb;
    let d = textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>(-ts.x,  ts.y), 0.0).rgb;
    let e = textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>( ts.x,  ts.y), 0.0).rgb;
    return vec4<f32>((c + a + b + d + e) * 0.125, 1.0);
}

@fragment
fn fs_upsample(in: VsOut) -> @location(0) vec4<f32> {
    let ts = u_fx.texel_size;
    var sum = vec3<f32>(0.0);
    sum += textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>(-ts.x, -ts.y), 0.0).rgb;
    sum += textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>( 0.0,  -ts.y), 0.0).rgb * 2.0;
    sum += textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>( ts.x, -ts.y), 0.0).rgb;
    sum += textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>(-ts.x,  0.0), 0.0).rgb * 2.0;
    sum += textureSampleLevel(t_src, s_linear, in.uv, 0.0).rgb * 4.0;
    sum += textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>( ts.x,  0.0), 0.0).rgb * 2.0;
    sum += textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>(-ts.x,  ts.y), 0.0).rgb;
    sum += textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>( 0.0,  ts.y), 0.0).rgb * 2.0;
    sum += textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>( ts.x,  ts.y), 0.0).rgb;
    return vec4<f32>(sum * (1.0 / 16.0), 1.0);
}

fn hash12(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

// Soft shoulder above a 0.8 knee: identity for normal colours, rolls highlights
// off towards 1.0. Every channel is scaled by the same factor, so hue and
// saturation survive (no grey wash on bright neon).
fn shoulder(m: f32) -> f32 {
    let k = 0.8;
    var f = m;
    if (m > k) {
        f = k + (1.0 - k) * (1.0 - exp(-(m - k) / (1.0 - k)));
    }
    return f / max(m, 1e-4);
}

@fragment
fn fs_composite(in: VsOut) -> @location(0) vec4<f32> {
    // Edge distance from center (0 center, ~1.41 corners)
    let center_d = in.uv * 2.0 - 1.0;
    let edge = length(center_d * vec2<f32>(0.92, 1.05));
    let radial = center_d / max(length(center_d), 1e-4);
    let calm = u_fx.reduce_motion < 0.5;

    // Shockwaves: a thin refracting ring around each explosion radius.
    var shock_disp = vec2<f32>(0.0);
    if (calm) {
        for (var i = 0u; i < 4u; i = i + 1u) {
            let s = u_fx.shocks[i];
            if (s.w > 0.001) {
                let delta = (in.uv - s.xy) * u_fx.resolution;
                let d = length(delta);
                let band = exp(-pow((d - s.z) / 14.0, 2.0));
                let dir = delta / max(d, 1e-4);
                shock_disp -= dir * band * s.w * 16.0 / u_fx.resolution;
            }
        }
    }

    // Hit flash: chromatic aberration that grows toward the edges.
    var ca = vec2<f32>(0.0);
    if (calm && u_fx.hit_flash > 0.001) {
        ca = radial * smoothstep(0.35, 1.35, edge) * u_fx.hit_flash * 0.0045;
    }

    // Chromatic split: three taps, one per channel, shared by shock and hit flash.
    let scene = vec3<f32>(
        textureSampleLevel(t_src, s_linear, in.uv + shock_disp * 1.05 + ca, 0.0).r,
        textureSampleLevel(t_src, s_linear, in.uv + shock_disp, 0.0).g,
        textureSampleLevel(t_src, s_linear, in.uv + shock_disp * 0.95 - ca, 0.0).b,
    );
    let bloom = textureSampleLevel(t_bloom, s_linear, in.uv, 0.0).rgb;

    var col = scene + bloom * (u_fx.bloom_intensity * u_fx.fx_strength);

    // Hue-preserving filmic curve: scale all channels by the brightest one.
    let mx = max(col.r, max(col.g, col.b));
    col = col * shoulder(mx);

    // Light vignette
    let vig_base = 0.10 + 0.08 * u_fx.combat_intensity * u_fx.fx_strength;
    col *= 1.0 - smoothstep(0.66, 1.46, edge) * vig_base;

    // Perfect Dodge Focus: cool silver desaturation at the edges, brighter lights.
    if (u_fx.focus > 0.001) {
        let lum = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
        let silver = vec3<f32>(lum * 0.90, lum * 0.97, lum * 1.10);
        let fm = smoothstep(0.25, 1.2, edge) * u_fx.focus;
        col = mix(col, silver, clamp(fm * 0.6, 0.0, 0.6));
        // Lift the brights only; a pivoted contrast curve would crush the dark floor to black.
        col *= 1.0 + 0.18 * u_fx.focus * smoothstep(0.05, 0.5, lum);
        col *= 1.0 - 0.16 * u_fx.focus * smoothstep(0.55, 1.4, edge);
    }

    // Low HP danger: soft red pulse at the screen edges only.
    if (u_fx.low_hp_danger > 0.001) {
        let danger_mask = smoothstep(0.7, 1.4, edge) * u_fx.low_hp_danger;
        col = mix(col, vec3<f32>(0.72, 0.04, 0.10), clamp(danger_mask * 0.5, 0.0, 0.6));
    }

    // Boss mood: warm edge vignette instead of bands.
    if (u_fx.boss_active > 0.001) {
        let warm = smoothstep(0.7, 1.4, edge) * u_fx.boss_active * u_fx.fx_strength;
        col = mix(col, col * vec3<f32>(1.10, 0.96, 0.80) + vec3<f32>(0.012, 0.004, 0.0), clamp(warm * 0.6, 0.0, 0.5));
    }

    // Gameplay reaction flashes
    if (u_fx.hit_flash > 0.001) {
        let edge_hit = smoothstep(0.80, 1.50, edge) * u_fx.hit_flash;
        col = mix(col, vec3<f32>(0.70, 0.04, 0.08), clamp(edge_hit * 0.45, 0.0, 0.45));
    }
    if (u_fx.dash_pulse > 0.001) {
        let edge_d = smoothstep(0.50, 1.35, edge) * u_fx.dash_pulse;
        col += vec3<f32>(0.18, 0.55, 0.85) * edge_d * 0.45;
    }
    if (u_fx.boost_pulse > 0.001) {
        let edge_b = smoothstep(0.52, 1.38, edge) * u_fx.boost_pulse;
        col += vec3<f32>(0.85, 0.38, 0.08) * edge_b * 0.40;
    }
    if (u_fx.ultra_flash > 0.001) {
        // Short radial glow centred on the arena.
        let g = exp(-dot(center_d, center_d) * 1.8);
        col += vec3<f32>(0.95, 0.80, 0.48) * (u_fx.ultra_flash * (0.10 + 0.30 * g));
    }
    if (u_fx.boss_flash > 0.001) {
        // Squared, so the white-out is brief and the scene is readable again at once.
        col += vec3<f32>(1.0, 0.92, 0.78) * (u_fx.boss_flash * u_fx.boss_flash * 0.30);
    }

    // Screen transition curtain fade
    col *= (1.0 - clamp(u_fx.fade_alpha, 0.0, 1.0));
    col = max(col, vec3<f32>(0.0));

    // Triangular dither of one 8-bit step. Output is linear, so scale the step by the slope of
    // the sRGB curve; a constant step would show as grain in dark areas.
    let px = in.uv * u_fx.resolution;
    let dither = hash12(px) + hash12(px + 17.0) - 1.0;
    col += dither / 255.0 * (2.2 * pow(max(col, vec3<f32>(1e-4)), vec3<f32>(0.55)));

    if (u_fx.is_srgb_output < 0.5) {
        col = pow(max(col, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));
    }
    return vec4<f32>(col, 1.0);
}
