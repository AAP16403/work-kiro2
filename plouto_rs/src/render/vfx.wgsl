// Procedural effect materials (kinds 10 and up). Loaded together with sdf_shader.wgsl.
//
// Billboards: p0 = centre, p1 = half size. Segments (lightning, beam, comet): p0 -> p1.
// color.rgb is a linear tint, color.a the overall opacity. y points up.

const TAU: f32 = 6.2831853;
const HOT: vec3<f32> = vec3<f32>(1.0, 0.93, 0.80);

/// Hottest colour of a tint. Warm tints climb through yellow; mixing them with white gives pink.
fn hot_of(tint: vec3<f32>) -> vec3<f32> {
    let m = max(tint.r, max(tint.g, tint.b)) + 1e-4;
    let warm = clamp((tint.r - tint.b) / m * 1.3 - 0.25, 0.0, 1.0);
    let gold = mix(vec3<f32>(1.0, 0.62, 0.20), vec3<f32>(1.0, 0.82, 0.42), clamp(tint.g / m, 0.0, 1.0));
    return mix(mix(tint / m, vec3<f32>(1.0), 0.80), gold, warm);
}

fn hash11(x: f32) -> f32 {
    return hash21(vec2<f32>(x, x * 1.7 + 3.1));
}

/// Jagged 1D noise in -1..1 (straight pieces, unlike the smooth value noise).
fn jag(x: f32) -> f32 {
    let i = floor(x);
    return mix(hash11(i), hash11(i + 1.0), x - i) * 2.0 - 1.0;
}

fn fbm2(p: vec2<f32>) -> f32 {
    return vnoise(p) * 0.62 + vnoise(p * 2.3 + 11.7) * 0.38;
}

fn turn(p: vec2<f32>, a: f32) -> vec2<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec2<f32>(p.x * c - p.y * s, p.x * s + p.y * c);
}

/// Smoke -> tinted ember -> bright flame -> white-hot.
fn heat_ramp(heat: f32, tint: vec3<f32>) -> vec3<f32> {
    let hot = hot_of(tint);
    let bright = mix(tint, hot, 0.22);
    var c = mix(vec3<f32>(0.016, 0.013, 0.016), tint * 0.38, smoothstep(0.08, 0.36, heat));
    c = mix(c, bright * 1.25, smoothstep(0.32, 0.62, heat));
    return mix(c, mix(hot, HOT, smoothstep(0.88, 1.0, heat) * 0.7) * 2.1, smoothstep(0.64, 0.92, heat));
}

// params = (progress, seed, _, _)
fn vfx_fireball(l: vec2<f32>, p: f32, seed: f32, tint: vec3<f32>) -> vec4<f32> {
    let grow = 0.50 + 0.46 * (1.0 - pow(1.0 - p, 3.0));
    let d = length(l) / grow;
    if (d > 1.5) {
        return vec4<f32>(0.0);
    }
    let q = l / grow + vec2<f32>(seed * 7.3, seed * 3.1 - p * 0.9);
    let n = fbm(q * 1.9);
    let fine = fbm(q * 4.2 + vec2<f32>(n * 1.6, p * 1.4));
    let body = 1.0 - smoothstep(0.50, 0.98, d + (n - 0.48) * 1.05);
    // The cloud is eaten away from thin areas first.
    let eat = smoothstep(0.30, 1.0, p);
    let keep = smoothstep(eat - 0.16, eat + 0.12, n * 0.55 + fine * 0.55 + (1.0 - d) * 0.16);
    let heat = clamp((1.12 - d * 0.62) * (1.18 - p * 1.65) + (fine - 0.48) * 0.95, 0.0, 1.0);
    return vec4<f32>(heat_ramp(heat, tint), body * keep * mix(1.0, 0.62, p));
}

fn vfx_smoke(l: vec2<f32>, p: f32, seed: f32, tint: vec3<f32>) -> vec4<f32> {
    let q = l * 1.35 + vec2<f32>(seed * 5.7, seed * 9.1 - p * 0.6);
    let n = fbm(q * 1.6);
    let lit = fbm(q * 1.6 + vec2<f32>(-0.16, 0.20)) - n;
    let body = 1.0 - smoothstep(0.35, 0.95, length(l) + (n - 0.5) * 0.9);
    let shade = clamp(0.55 - lit * 2.4, 0.18, 1.25);
    return vec4<f32>(tint * shade * 1.5, clamp(body * 1.5, 0.0, 1.0) * smoothstep(0.0, 0.10, p) * (1.0 - p * p));
}

/// Jagged bolt around a straight axis: `v` is the offset in px, `s` runs 0..1.
fn bolt(s: f32, v: f32, len_px: f32, width: f32, seed: f32) -> f32 {
    let envelope = sin(clamp(s, 0.0, 1.0) * 3.14159);
    let x = s * len_px;
    let off = (jag(x * 0.030 + seed) * 0.70 + jag(x * 0.095 + seed * 2.3) * 0.34) * envelope;
    return abs(v - off * min(len_px * 0.10, 26.0) - 0.0 * width);
}

// params = (progress, time, seed, core half width px)
fn vfx_lightning(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>, params: vec4<f32>, tint: vec3<f32>) -> vec4<f32> {
    let axis = b - a;
    let len_px = max(length(axis), 1.0);
    let dir = axis / len_px;
    let rel = p - a;
    let s = dot(rel, dir) / len_px;
    let v = dot(rel, vec2<f32>(-dir.y, dir.x));
    let w = max(params.w, 0.6);
    // The path jumps about 18 times a second, like a real arc.
    let step_t = floor(params.y * 18.0);
    let seed = params.z * 13.0 + step_t * 3.7;
    let ends = smoothstep(-0.02, 0.015, s) * (1.0 - smoothstep(0.985, 1.02, s));
    let d = bolt(s, v, len_px, w, seed);
    let d2 = bolt(s, v, len_px, w, seed + 41.0);
    var core = exp(-pow(d / w, 2.0));
    var glow = 1.0 / (1.0 + pow(d / (w * 2.2), 2.0));
    core += 0.45 * exp(-pow(d2 / (w * 0.55), 2.0));
    // Two forks leave the main path and thin out.
    for (var i = 0; i < 2; i = i + 1) {
        let fi = f32(i);
        let s0 = 0.18 + 0.44 * hash11(seed + fi * 9.0);
        let t = (s - s0) / 0.26;
        if (t > 0.0 && t < 1.0) {
            let side = select(-1.0, 1.0, hash11(seed + fi * 5.0) > 0.5);
            let fork = abs(v - side * t * min(len_px * 0.20, 46.0) - jag(t * 5.0 + seed + fi) * 5.0);
            core += (1.0 - t) * 0.7 * exp(-pow(fork / (w * 0.6), 2.0));
            glow += (1.0 - t) * 0.25 / (1.0 + pow(fork / (w * 1.6), 2.0));
        }
    }
    let fade = pow(1.0 - params.x, 1.4) * (0.75 + 0.25 * hash11(step_t + params.z));
    let col = tint * glow * 0.85 + hot_of(tint) * core * 2.4;
    return vec4<f32>(col, clamp(glow * 0.9 + core, 0.0, 1.0) * ends * fade);
}

// params = (fade 0..1, time, seed, half width px)
fn vfx_beam(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>, params: vec4<f32>, tint: vec3<f32>) -> vec4<f32> {
    let axis = b - a;
    let len_px = max(length(axis), 1.0);
    let dir = axis / len_px;
    let rel = p - a;
    let s = dot(rel, dir);
    let hw = max(params.w, 1.0);
    let v = dot(rel, vec2<f32>(-dir.y, dir.x)) / hw;
    let flow = fbm(vec2<f32>(s / hw * 0.30 - params.y * 7.0, v * 0.9 + params.z * 9.0));
    let streak = vnoise(vec2<f32>(s / hw * 0.10 - params.y * 13.0, v * 3.2 + params.z * 5.0));
    let caps = smoothstep(-hw * 0.9, hw * 0.6, s) * (1.0 - smoothstep(len_px - hw * 0.6, len_px + hw * 0.9, s));
    let av = abs(v);
    let shell = 1.0 - smoothstep(0.45, 1.25, av + (flow - 0.5) * 1.1);
    let core = exp(-av * av * 7.0) * (0.72 + 0.5 * streak);
    let halo = exp(-av * 0.95) * 0.30;
    // Bright muzzle where the beam starts
    let source = exp(-pow(length(vec2<f32>(s / hw, v)) * 0.55, 2.0));
    let col = tint * (shell * (0.75 + 0.7 * flow) + halo) + hot_of(tint) * (core * 2.3 + source * 1.2);
    return vec4<f32>(col, clamp(shell * 0.9 + halo + core, 0.0, 1.0) * caps * params.x);
}

// params = (time, seed, head radius px, style). Styles: 0 friendly bolt, 1 hostile orb, 2 plasma, 3 spark
fn vfx_comet(p: vec2<f32>, head: vec2<f32>, tail: vec2<f32>, params: vec4<f32>, tint: vec3<f32>) -> vec4<f32> {
    let axis = tail - head;
    let len_px = max(length(axis), 0.01);
    let dir = axis / len_px;
    let rel = p - head;
    let r = params.z;
    let t = dot(rel, dir) / len_px;
    let v = dot(rel, vec2<f32>(-dir.y, dir.x));
    let d = length(rel) / r;
    let style = params.w;
    let time = params.x;

    // Tail: tapers, breaks into wisps and flickers.
    let wisp = fbm2(vec2<f32>(t * len_px / r * 0.55 - time * 9.0, v / r * 1.1 + params.y * 17.0));
    let tt = clamp(t, 0.0, 1.0);
    let half_w = r * mix(0.92, 0.10, pow(tt, 0.75)) * (0.72 + 0.6 * wisp);
    let in_tail = smoothstep(-0.02, 0.06, t) * (1.0 - smoothstep(0.55, 1.0, t));
    let tail_a = (1.0 - smoothstep(half_w * 0.35, half_w, abs(v))) * in_tail * (1.0 - tt * 0.75);
    let tail_col = mix(mix(tint, hot_of(tint), 0.6) * 1.5, tint * 0.9, smoothstep(0.0, 0.45, tt));

    if (style > 2.5) {
        // Lens shape: pointed at both ends, hottest just behind the front.
        let lens = max(r * smoothstep(0.0, 0.22, t) * (1.0 - tt), 0.30);
        let core = (1.0 - smoothstep(0.0, 1.0, abs(v) / lens)) * step(0.0, t) * step(t, 1.0);
        return vec4<f32>(mix(tint, hot_of(tint), 0.8 * (1.0 - tt)) * 1.7, core * (1.0 - tt));
    }

    let ang = atan2(rel.y, rel.x);
    let swirl = fbm2(turn(rel / r, time * 5.0 + d * 1.6) * 1.7 + params.y * 9.0);
    var head_a = 1.0 - smoothstep(0.86, 1.06, d + (swirl - 0.5) * select(0.10, 0.34, style > 1.5));
    var head_col = mix(hot_of(tint) * 2.1, tint * 1.45, smoothstep(0.18, 0.80, d + (swirl - 0.5) * 0.7));
    let halo = exp(-max(d - 0.9, 0.0) * 1.9) * 0.34;
    var col = mix(tail_col, head_col, head_a);
    var alpha = max(tail_a, head_a);
    if (style > 0.5 && style < 1.5) {
        // Hostile shots keep a dark rim so they read on top of any effect.
        head_col = mix(mix(hot_of(tint), vec3<f32>(1.0), 0.45) * 2.0, tint * 1.35, smoothstep(0.30, 0.62, d));
        let rim = smoothstep(0.80, 0.90, d) * (1.0 - smoothstep(1.10, 1.24, d));
        col = mix(tail_col, head_col, 1.0 - smoothstep(0.84, 0.94, d));
        col = mix(col, vec3<f32>(0.012, 0.006, 0.012), rim * 0.92);
        alpha = max(alpha, rim);
    }
    col = mix(tint * 0.95, col, clamp(alpha * 1.4, 0.0, 1.0));
    return vec4<f32>(col, clamp(alpha + halo * (1.0 - alpha), 0.0, 1.0));
}

/// Nearest and second-nearest cell distance.
fn cells(p: vec2<f32>, time: f32) -> vec3<f32> {
    let i = floor(p);
    let f = p - i;
    var d1 = 9.0;
    var d2 = 9.0;
    var id = 0.0;
    for (var y = -1; y <= 1; y = y + 1) {
        for (var x = -1; x <= 1; x = x + 1) {
            let g = vec2<f32>(f32(x), f32(y));
            let h = hash21(i + g + 0.5);
            let o = g + 0.5 + 0.36 * vec2<f32>(sin(time + h * TAU), cos(time * 0.8 + h * 17.0)) - f;
            let d = dot(o, o);
            if (d < d1) {
                d2 = d1;
                d1 = d;
                id = h;
            } else if (d < d2) {
                d2 = d;
            }
        }
    }
    return vec3<f32>(sqrt(d1), sqrt(d2), id);
}

// params = (time, seed, style, growth 0..1). Styles: 0 molten rock, 1 acid
fn vfx_pool(l: vec2<f32>, params: vec4<f32>, tint: vec3<f32>) -> vec4<f32> {
    let r = length(l);
    let time = params.x;
    let u = l / max(r, 1e-3);
    let wob = vnoise(u * 2.1 + params.y * 13.0) * 0.20 + vnoise(u * 5.0 + params.y * 7.0 + time * 0.25) * 0.09;
    let rim = (0.98 - wob) * (0.25 + 0.75 * params.w);
    let sd = r - rim;
    let inside = 1.0 - smoothstep(-0.03, 0.02, sd);
    let halo = exp(-max(sd, 0.0) * 13.0) * 0.32;
    if (inside + halo < 0.01) {
        return vec4<f32>(0.0);
    }
    let edge = exp(-pow(sd * 15.0 + 0.55, 2.0));
    var col: vec3<f32>;
    var a = 0.0;
    if (params.z < 0.5) {
        // Dark crust plates drifting on glowing rock
        let c = cells(l * 3.4 + params.y * 5.0 + vec2<f32>(time * 0.12, 0.0), time * 0.5);
        let seam = 1.0 - smoothstep(0.02, 0.26, c.y - c.x);
        let pulse = 0.75 + 0.25 * sin(time * 2.6 + c.z * 9.0);
        let glow = clamp(seam + smoothstep(0.5, 0.0, r) * 0.35, 0.0, 1.0) * pulse;
        col = mix(vec3<f32>(0.030, 0.012, 0.010), tint * 1.2, glow) + hot_of(tint) * pow(seam, 3.0) * 1.2 * pulse;
        a = 0.95;
    } else {
        // Translucent liquid: ripples, bubbles that swell and pop, wet highlight
        let rip = fbm(l * 2.6 + vec2<f32>(time * 0.18, -time * 0.12) + params.y * 3.0);
        col = mix(tint * 0.10, tint * 0.42, smoothstep(0.30, 0.72, rip));
        let c = cells(l * 3.1 + params.y * 9.0, 0.0);
        let life = fract(time * (0.35 + 0.35 * c.z) + c.z * 7.0);
        let br = 0.10 + 0.24 * life;
        let bub = c.x / br;
        let shell = exp(-pow((bub - 0.86) * 6.0, 2.0)) * (1.0 - smoothstep(0.86, 1.0, life));
        col += tint * shell * 1.3 + vec3<f32>(0.9, 1.0, 0.8) * pow(max(1.0 - bub * 1.8, 0.0), 2.0) * 0.35 * step(life, 0.9);
        a = 0.80;
    }
    col += tint * edge * 1.15;
    return vec4<f32>(mix(tint * 0.8, col, inside), max(inside * a, halo));
}

// p0 = base centre, l.x in -1..1, l.y in 0..1 upwards. params = (time, seed, strength, _)
fn vfx_flame(l: vec2<f32>, params: vec4<f32>, tint: vec3<f32>) -> vec4<f32> {
    let y = l.y;
    let sway = (vnoise(vec2<f32>(y * 1.6 - params.x * 1.7, params.y * 7.0)) - 0.5) * y * 0.9;
    let x = l.x + sway;
    let n = fbm(vec2<f32>(x * 2.0 + params.y * 11.0, y * 1.8 - params.x * 2.9));
    // Narrow foot, wide belly, torn tips
    let foot = mix(0.50, 1.0, smoothstep(0.0, 0.26, y));
    let body = 1.0 - pow(abs(x) / foot, 1.7) * (1.05 + y * 1.7) - y * 0.95;
    let f = body + (n - 0.50) * (0.75 + y * 1.9);
    let m = smoothstep(0.02, 0.30, f) * smoothstep(-0.02, 0.07, y);
    let heat = clamp(0.30 + f * 0.78, 0.0, 1.0);
    return vec4<f32>(heat_ramp(heat, tint), m * params.z);
}

// Ground blast wave. The caller grows p1. params = (progress, time, seed, front thickness 0..1)
fn vfx_blast_ring(l: vec2<f32>, params: vec4<f32>, tint: vec3<f32>) -> vec4<f32> {
    let r = length(l);
    let ang = atan2(l.y, l.x);
    let u = vec2<f32>(cos(ang), sin(ang));
    let ragged = (vnoise(u * 5.0 + params.z * 9.0) - 0.5) * 0.05;
    let x = r - 0.90 + ragged;
    let th = max(params.w, 0.012);
    let front = exp(-pow(x / th, 2.0));
    let inner = smoothstep(0.30, 0.90, r) * step(x, 0.0);
    let rays = fbm2(vec2<f32>(u.x * 9.0 + u.y * 4.0, u.y * 9.0 - r * 2.2) + params.z * 5.0);
    let wake = inner * smoothstep(0.28, 0.80, rays) * exp(x * 3.2);
    let fade = pow(1.0 - params.x, 1.25);
    let col = mix(tint, hot_of(tint), 0.6 * front) * (front * 1.7 + wake * 1.1);
    return vec4<f32>(col, clamp(front + wake * 0.7, 0.0, 1.0) * fade);
}

fn line_px(d: f32, half_w: f32, aa: f32) -> f32 {
    return 1.0 - smoothstep(half_w, half_w + aa, abs(d));
}

// Magic circle. params = (time, fill 0..1, style, px per unit). Styles: 0 full sigil, 1 light pad
fn vfx_sigil(l: vec2<f32>, params: vec4<f32>, tint: vec3<f32>) -> vec4<f32> {
    let r = length(l);
    if (r > 1.0) {
        return vec4<f32>(0.0);
    }
    let time = params.x;
    let aa = 1.6 / max(params.w, 8.0);
    let ang = atan2(l.y, l.x);
    // Large circles keep a slim band with more, smaller glyphs instead of scaling them up.
    let slim = clamp(105.0 / max(params.w, 1.0), 0.16, 1.0);
    let band = 0.94 - 0.07 * slim;
    var ink = line_px(r - 0.94, aa * 0.9, aa) + 0.55 * line_px(r - (0.94 - 0.14 * slim), aa * 0.4, aa);
    // Glyph band between the two rings, slowly turning
    let cells_n = floor(select(18.0, 12.0, params.z > 0.5) / slim);
    let ga = (ang + time * 0.35) / TAU * cells_n;
    let gid = floor(ga);
    let gx = fract(ga) - 0.5;
    let gy = (r - band) / (0.05 * slim);
    let h = hash11(gid + 3.0);
    if (abs(gy) < 1.0 && abs(gx) < 0.36) {
        let bar1 = line_px(gx + 0.20 * (h - 0.5), 0.05, 0.05);
        let bar2 = line_px(gy - (h * 1.4 - 0.7), 0.16, 0.16) * step(0.3, h);
        let bar3 = line_px(gx * 2.0 - gy * select(1.0, -1.0, h > 0.5) * 0.5, 0.10, 0.10) * step(h, 0.7);
        ink += max(bar1, max(bar2, bar3)) * 0.85;
    }
    if (params.z < 0.5) {
        // Counter-turning hexagram
        for (var k = 0; k < 2; k = k + 1) {
            let q = turn(l, -time * 0.5 + f32(k) * 3.14159);
            let a = atan2(q.y, q.x);
            let seg = TAU / 3.0;
            let e = cos(a - seg * floor(a / seg + 0.5)) * r - 0.40;
            ink += 0.75 * line_px(e, aa * 0.6, aa) * step(r, 0.80);
        }
        ink += 0.6 * line_px(r - 0.40, aa * 0.5, aa);
    }
    // Completed part of the outer ring burns brighter.
    let done = step(fract(0.25 - ang / TAU), params.y);
    let arc = done * exp(-pow((r - band) / (0.055 * slim), 2.0));
    let wash = exp(-(1.0 - r) * 5.5) * 0.22 + 0.05;
    let shimmer = 0.80 + 0.20 * sin(time * 3.0 + ang * 3.0);
    let col = tint * (wash + arc * 0.9) + mix(tint, hot_of(tint), 0.5) * ink * (1.15 * shimmer + arc);
    return vec4<f32>(col, clamp(wash * 1.2 + ink * 0.95 + arc * 0.7, 0.0, 1.0));
}

// Danger area. params = (progress, time, flash 0..1, px per unit)
fn vfx_warning(l: vec2<f32>, params: vec4<f32>, tint: vec3<f32>) -> vec4<f32> {
    let r = length(l);
    if (r > 1.02) {
        return vec4<f32>(0.0);
    }
    let aa = 1.5 / max(params.w, 8.0);
    let ang = atan2(l.y, l.x);
    let fill = clamp(params.x, 0.0, 1.0);
    let in_fill = 1.0 - smoothstep(fill - aa, fill + aa, r);
    // Chevrons slide inwards across the whole area.
    let chev = abs(fract(ang / TAU * 12.0) - 0.5);
    let stripe = smoothstep(0.42, 0.50, fract(r * 5.0 + chev * 0.8 + params.y * 0.9)) * 0.5;
    let lead = exp(-pow((r - fill) * 13.0, 2.0)) * step(r, 1.0);
    let rim = line_px(r - 0.965, aa * 1.1, aa);
    let rim_glow = exp(-abs(r - 0.965) * 15.0) * 0.45;
    let ticks = line_px(fract(ang / TAU * 24.0) - 0.5, 0.10, 0.05) * smoothstep(0.86, 0.88, r) * step(r, 0.95);
    let base = 0.13 + 0.10 * stripe;
    var a = base + in_fill * (0.20 + 0.16 * stripe + 0.22 * r) + lead * 0.42 + rim + rim_glow + ticks * 0.55;
    a = clamp(a + params.z * 0.30 * step(r, 0.97), 0.0, 1.0);
    let bright = clamp(rim + lead * 0.7 + ticks * 0.5 + params.z * 0.5, 0.0, 1.0);
    let col = mix(tint * 0.42, mix(tint, hot_of(tint), 0.22) * 1.25, bright);
    return vec4<f32>(col, a);
}

// Energy bubble. params = (time, hit 0..1, hit angle, charge 0..1)
fn vfx_bubble(l: vec2<f32>, params: vec4<f32>, tint: vec3<f32>) -> vec4<f32> {
    let r = length(l);
    let out_glow = exp(-max(r - 0.92, 0.0) * 16.0) * 0.35;
    if (r > 0.93) {
        return vec4<f32>(tint, out_glow * step(r, 1.0) * (1.0 - smoothstep(0.95, 1.0, r)));
    }
    let b = l / 0.93;
    let nz = sqrt(max(1.0 - dot(b, b), 0.0));
    let fres = pow(1.0 - nz, 2.4);
    let s = b / (nz + 0.75) * 5.2 + vec2<f32>(params.x * 0.10, 0.0);
    let hx = hex_cell(s);
    let edge = 1.0 - smoothstep(0.015, 0.075, hx.z);
    let twinkle = 0.45 + 0.55 * sin(params.x * 1.7 + hash21(hx.xy) * 40.0);
    let hit_dir = vec2<f32>(cos(params.z), sin(params.z));
    let hd = length(b - hit_dir * 0.75);
    let wave = exp(-pow((hd - (1.0 - params.y) * 1.7) * 6.0, 2.0)) * params.y;
    let hot = exp(-hd * 3.2) * params.y;
    let spec = pow(max(dot(vec3<f32>(b, nz), normalize(vec3<f32>(-0.55, 0.62, 0.56))), 0.0), 26.0);
    let v = fres * 1.15 + edge * (0.10 + 0.20 * twinkle * params.w + wave + hot) + spec * 0.55 + wave * 0.35 + hot * 0.6;
    return vec4<f32>(mix(tint, vec3<f32>(1.0), clamp(spec + hot * 0.6 + fres * 0.2, 0.0, 0.8)) * (0.6 + v), clamp(v * 0.85 + 0.05, 0.0, 1.0));
}

// Swirl on the ground. params = (time, spin, style, _). Styles: 0 energy vortex, 1 black hole
fn vfx_vortex(l: vec2<f32>, params: vec4<f32>, tint: vec3<f32>) -> vec4<f32> {
    let r = length(l);
    if (r > 1.0) {
        return vec4<f32>(0.0);
    }
    let q = turn(l, params.x * params.y + 2.6 / (r + 0.22));
    let n = fbm(q * 2.8 + 4.0);
    let arms = smoothstep(0.42, 0.78, n);
    let fade = smoothstep(1.0, 0.72, r);
    if (params.z < 0.5) {
        let eye = smoothstep(0.10, 0.34, r);
        let edge = exp(-pow((r - 0.93) * 20.0, 2.0)) * 0.6;
        let v = arms * fade * eye + edge;
        return vec4<f32>(mix(tint * 0.8, mix(tint, vec3<f32>(1.0), 0.5) * 1.6, arms * arms), clamp(v * 0.75 + 0.06 * fade, 0.0, 1.0));
    }
    let hole = 1.0 - smoothstep(0.20, 0.235, r);
    let photon = exp(-pow((r - 0.25) * 32.0, 2.0));
    let disc = arms * smoothstep(0.22, 0.32, r) * pow(1.0 - r, 0.8);
    let doppler = 0.65 + 0.55 * dot(l / max(r, 1e-3), vec2<f32>(-0.8, 0.6));
    let col = tint * disc * 2.1 * doppler + hot_of(tint) * photon * 2.6;
    return vec4<f32>(col * (1.0 - hole), clamp(hole + photon + disc * 1.1 + 0.42 * (1.0 - r), 0.0, 1.0));
}

// Star flash. params = (progress, rotation, long streak 0..1, seed)
fn vfx_star(l: vec2<f32>, params: vec4<f32>, tint: vec3<f32>) -> vec4<f32> {
    let r = length(l);
    let window = 1.0 - smoothstep(0.55, 1.0, r);
    let q = turn(l, params.y);
    let sharp = 26.0 + 60.0 * params.x;
    let a = exp(-abs(q.y) * sharp) * exp(-abs(q.x) * (2.6 - params.z));
    let b = exp(-abs(q.x) * sharp) * exp(-abs(q.y) * 3.6);
    let d = turn(q, 0.7854);
    let c = (exp(-abs(d.y) * sharp * 1.6) * exp(-abs(d.x) * 7.0) + exp(-abs(d.x) * sharp * 1.6) * exp(-abs(d.y) * 7.0)) * 0.5;
    let core = exp(-r * r * (26.0 + 60.0 * params.x));
    let halo = exp(-r * 5.2) * 0.34;
    let v = (a + b + c) * 0.95 + core * 1.5 + halo;
    let fade = pow(1.0 - params.x, 1.5);
    return vec4<f32>(mix(tint, hot_of(tint), clamp(core + (a + b) * 0.55, 0.0, 1.0)) * 1.9, clamp(v, 0.0, 1.0) * fade * window);
}

// Light shaft standing on p0. params = (time, seed, _, _)
fn vfx_pillar(l: vec2<f32>, params: vec4<f32>, tint: vec3<f32>) -> vec4<f32> {
    let y = clamp(l.y, 0.0, 1.0);
    let x = abs(l.x);
    let rise = vnoise(vec2<f32>(l.x * 3.0 + params.y * 9.0, y * 3.0 - params.x * 1.3));
    let shaft = exp(-x * x * 9.0) * pow(1.0 - y, 1.6) * (0.55 + 0.6 * rise);
    let core = exp(-x * x * 40.0) * pow(1.0 - y, 2.0) * 0.85;
    // Motes float up the shaft, each column at its own pace so they never line up in rows
    let lane = hash11(floor(l.x * 2.5) + params.y * 57.0);
    let m = vec2<f32>(l.x * 2.5, y * (5.0 + 3.0 * lane) - params.x * (1.0 + 1.2 * lane) + lane * 9.0);
    let id = floor(m);
    let h = hash21(id + params.y * 31.0);
    let md = length((fract(m) - vec2<f32>(0.25 + 0.5 * h, 0.5)) * vec2<f32>(0.55, 1.0));
    let mote = exp(-md * md * 130.0) * step(0.45, h) * (1.0 - y) * smoothstep(0.02, 0.10, y);
    let v = shaft * 0.55 + core + mote;
    return vec4<f32>(mix(tint, vec3<f32>(1.0), clamp(core + mote, 0.0, 0.7)) * 1.3, clamp(v, 0.0, 1.0) * smoothstep(-0.03, 0.03, l.y));
}

// Burn mark left on the plates. params = (progress, seed, glow 0..1, _)
fn vfx_scorch(l: vec2<f32>, params: vec4<f32>, tint: vec3<f32>) -> vec4<f32> {
    let r = length(l);
    let u = l / max(r, 1e-3);
    let rays = vnoise(u * 6.0 + params.y * 9.0);
    let n = fbm(l * 3.0 + params.y * 5.0);
    let body = 1.0 - smoothstep(0.25, 0.92, r + (rays - 0.5) * 0.55 + (n - 0.5) * 0.5);
    let vein = 1.0 - smoothstep(0.0, 0.07, abs(n - 0.5));
    let ember = vein * pow(1.0 - params.x, 2.5) * params.z * smoothstep(0.85, 0.15, r);
    let a = body * 0.78 * (1.0 - smoothstep(0.55, 1.0, params.x));
    return vec4<f32>(mix(vec3<f32>(0.004, 0.004, 0.006), mix(tint, hot_of(tint), 0.5) * 1.5, ember), max(a, ember * body));
}

fn vfx_material(in: VertexOut) -> vec4<f32> {
    let p = in.world_pos;
    let tint = in.color.rgb;
    let l = (p - in.p0) / max(abs(in.p1), vec2<f32>(0.01));
    let up = vec2<f32>(l.x, l.y);
    var c = vec4<f32>(0.0);
    switch (in.kind) {
        case 10u: { c = vfx_fireball(l, in.params.x, in.params.y, tint); }
        case 11u: { c = vfx_smoke(l, in.params.x, in.params.y, tint); }
        case 12u: { c = vfx_lightning(p, in.p0, in.p1, in.params, tint); }
        case 13u: { c = vfx_beam(p, in.p0, in.p1, in.params, tint); }
        case 14u: { c = vfx_comet(p, in.p0, in.p1, in.params, tint); }
        case 15u: { c = vfx_pool(l, in.params, tint); }
        case 16u: { c = vfx_flame(up, in.params, tint); }
        case 17u: { c = vfx_blast_ring(l, in.params, tint); }
        case 18u: { c = vfx_sigil(l, in.params, tint); }
        case 19u: { c = vfx_warning(l, in.params, tint); }
        case 20u: { c = vfx_bubble(l, in.params, tint); }
        case 21u: { c = vfx_vortex(l, in.params, tint); }
        case 22u: { c = vfx_star(l, in.params, tint); }
        case 23u: { c = vfx_pillar(up, in.params, tint); }
        case 24u: { c = vfx_scorch(l, in.params, tint); }
        default: {}
    }
    return vec4<f32>(c.rgb, clamp(c.a, 0.0, 1.0) * in.color.a);
}
