struct ScreenUniform {
    resolution: vec2<f32>,
    _pad: vec2<f32>,
};

@group(0) @binding(0)
var<uniform> u_screen: ScreenUniform;

struct InstanceInput {
    @location(0) p0: vec2<f32>,
    @location(1) p1: vec2<f32>,
    @location(2) params: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) kind: u32,
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec2<f32>,
    @location(1) @interpolate(flat) p0: vec2<f32>,
    @location(2) @interpolate(flat) p1: vec2<f32>,
    @location(3) @interpolate(flat) params: vec4<f32>,
    @location(4) @interpolate(flat) color: vec4<f32>,
    @location(5) @interpolate(flat) kind: u32,
    @location(6) @interpolate(flat) aux0: vec4<f32>,
};

fn rot2_cs(p: vec2<f32>, c: f32, s: f32) -> vec2<f32> {
    return vec2<f32>(p.x * c - p.y * s, p.x * s + p.y * c);
}

@vertex
fn vs_main(
    @builtin(vertex_index) vidx: u32,
    inst: InstanceInput,
) -> VertexOut {
    var bmin = vec2<f32>(0.0);
    var bmax = vec2<f32>(0.0);
    var aux0 = vec4<f32>(0.0);
    var culled = false;
    let pad = 4.0;
    let tri_pad = 1.5;

    if (inst.kind == 0u) {
        // Ellipse / disc / ring / radial glow
        let stroke = max(inst.params.y, 0.0) * 0.5;
        let rot = inst.params.x;
        let rc = cos(rot);
        let rs = sin(rot);
        let c = abs(rc);
        let s = abs(rs);
        let rx = abs(inst.p1.x) + stroke;
        let ry = abs(inst.p1.y) + stroke;
        let ext = vec2<f32>(rx * c + ry * s + pad, rx * s + ry * c + pad);
        bmin = inst.p0 - ext;
        bmax = inst.p0 + ext;
        aux0 = vec4<f32>(rc, -rs, 0.0, 0.0);
    } else if (inst.kind == 1u) {
        // Capsule / line
        let r = abs(inst.params.x) + max(inst.params.y, 0.0) + pad;
        bmin = min(inst.p0, inst.p1) - vec2<f32>(r);
        bmax = max(inst.p0, inst.p1) + vec2<f32>(r);
    } else if (inst.kind == 2u) {
        // Oriented rounded rect
        let rot = inst.params.x;
        let rc = cos(rot);
        let rs = sin(rot);
        let stroke = max(inst.params.z, 0.0) * 0.5;
        let soft = max(inst.params.w, 0.0);
        let c = abs(rc);
        let s = abs(rs);
        let hw = abs(inst.p1.x) + stroke + soft + pad;
        let hh = abs(inst.p1.y) + stroke + soft + pad;
        let ext = vec2<f32>(hw * c + hh * s, hw * s + hh * c);
        bmin = inst.p0 - ext;
        bmax = inst.p0 + ext;
        aux0 = vec4<f32>(rc, -rs, 0.0, 0.0);
    } else if (inst.kind == 3u) {
        // Arc / sector
        let r = abs(inst.p1.x) + abs(inst.p1.y) + pad;
        let ay = select(inst.params.w, 1.0, inst.params.w <= 0.0);
        let ext = vec2<f32>(r, r * max(ay, 1.0));
        bmin = inst.p0 - ext;
        bmax = inst.p0 + ext;
        let tau = 6.283185307;
        let sweep = clamp(abs(inst.params.y), 0.0, tau);
        if (sweep <= 1e-4) {
            culled = true;
        }
        let mid = inst.params.x + select(-sweep * 0.5, sweep * 0.5, inst.params.y >= 0.0);
        let half_sw = sweep * 0.5;
        aux0 = vec4<f32>(cos(-mid), sin(-mid), cos(half_sw), sin(half_sw));
    } else if (inst.kind == 5u || inst.kind == 7u) {
        // Sky and darkness: always cover the whole view
        bmax = u_screen.resolution;
    } else if (inst.kind == 6u) {
        // Arena floor: the bounding box includes the side wall below the rim
        bmin = inst.p0 - inst.p1 * 1.06 - vec2<f32>(0.0, inst.p1.y * WALL_DEPTH);
        bmax = inst.p0 + inst.p1 * 1.06;
    } else if (inst.kind >= 10u) {
        if (inst.kind >= 12u && inst.kind <= 14u) {
            // Lightning, beam and comet run from p0 to p1; leave room for forks and halo.
            var reach = inst.params.w * 5.0 + 8.0;
            if (inst.kind == 12u) {
                reach = inst.params.w * 6.0 + min(length(inst.p1 - inst.p0) * 0.32, 80.0);
            } else if (inst.kind == 14u) {
                reach = inst.params.z * 3.2 + 2.0;
            }
            bmin = min(inst.p0, inst.p1) - vec2<f32>(reach);
            bmax = max(inst.p0, inst.p1) + vec2<f32>(reach);
        } else if (inst.kind == 16u || inst.kind == 23u) {
            // Flame and light pillar stand on their base.
            bmin = inst.p0 - vec2<f32>(inst.p1.x, inst.p1.y * 0.05);
            bmax = inst.p0 + inst.p1;
        } else {
            bmin = inst.p0 - inst.p1;
            bmax = inst.p0 + inst.p1;
        }
    } else {
        // Triangle (p0, p1, params.xy)
        let v2 = inst.params.xy;
        let e0 = inst.p1 - inst.p0;
        let e1 = v2 - inst.p1;
        let e2 = inst.p0 - v2;
        let area2 = e0.x * (v2.y - inst.p0.y) - e0.y * (v2.x - inst.p0.x);
        if (abs(area2) <= 1e-4) {
            culled = true;
        }
        let soft = max(inst.params.z, 0.0);
        bmin = min(min(inst.p0, inst.p1), v2) - vec2<f32>(tri_pad + soft);
        bmax = max(max(inst.p0, inst.p1), v2) + vec2<f32>(tri_pad + soft);
        aux0 = vec4<f32>(
            1.0 / max(dot(e0, e0), 1e-6),
            1.0 / max(dot(e1, e1), 1e-6),
            1.0 / max(dot(e2, e2), 1e-6),
            sign(e0.x * e2.y - e0.y * e2.x),
        );
    }

    if (bmax.x < 0.0 || bmin.x > u_screen.resolution.x || bmax.y < 0.0 || bmin.y > u_screen.resolution.y) {
        culled = true;
    }

    // Quad vertices from vidx 0..5
    var corner = vec2<f32>(0.0, 0.0);
    switch (vidx) {
        case 0u: { corner = vec2<f32>(0.0, 0.0); }
        case 1u: { corner = vec2<f32>(1.0, 0.0); }
        case 2u: { corner = vec2<f32>(1.0, 1.0); }
        case 3u: { corner = vec2<f32>(0.0, 0.0); }
        case 4u: { corner = vec2<f32>(1.0, 1.0); }
        default: { corner = vec2<f32>(0.0, 1.0); }
    }

    let pos = mix(bmin, bmax, corner);
    let ndc = (pos / max(u_screen.resolution, vec2<f32>(1.0))) * 2.0 - 1.0;

    var out: VertexOut;
    out.clip_pos = select(vec4<f32>(ndc, 0.0, 1.0), vec4<f32>(2.0, 2.0, 0.0, 1.0), culled);
    out.world_pos = pos;
    out.p0 = inst.p0;
    out.p1 = inst.p1;
    out.params = inst.params;
    out.color = inst.color;
    out.kind = inst.kind;
    out.aux0 = aux0;
    return out;
}

fn sd_segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let denom = max(dot(ba, ba), 1e-6);
    let h = clamp(dot(pa, ba) / denom, 0.0, 1.0);
    return length(pa - ba * h);
}

// ---------------------------------------------------------------- materials
/// Side wall height as a share of the arena's vertical screen radius.
const WALL_DEPTH: f32 = 0.075;
const ROOT2: f32 = 1.41421356;

fn hash21(p: vec2<f32>) -> f32 {
    var q = fract(vec3<f32>(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(hash21(i), hash21(i + vec2<f32>(1.0, 0.0)), u.x);
    let b = mix(hash21(i + vec2<f32>(0.0, 1.0)), hash21(i + vec2<f32>(1.0, 1.0)), u.x);
    return mix(a, b, u.y);
}

fn fbm(p0: vec2<f32>) -> f32 {
    var p = p0;
    var a = 0.5;
    var v = 0.0;
    for (var i = 0; i < 4; i = i + 1) {
        v += a * vnoise(p);
        p = vec2<f32>(p.x * 1.6 - p.y * 1.2, p.x * 1.2 + p.y * 1.6) + 7.3;
        a *= 0.5;
    }
    return v;
}

fn star_layer(p: vec2<f32>, cell: f32, density: f32, size: f32, time: f32) -> f32 {
    let g = p / cell;
    let id = floor(g);
    let h = hash21(id + 3.7);
    if (h > density) {
        return 0.0;
    }
    let jitter = vec2<f32>(hash21(id + 11.1), hash21(id + 27.9)) * 0.6 + 0.2;
    let d = length((fract(g) - jitter) * cell);
    let seed = hash21(id + 51.3);
    let twinkle = 0.75 + 0.25 * sin(time * (0.8 + seed * 2.0) + seed * 40.0);
    let r = size * (0.6 + 0.8 * seed);
    return (exp(-d * d / (r * r)) + 0.10 * exp(-d / (r * 2.4))) * twinkle * (0.35 + 0.65 * seed);
}

// p0 = camera offset in screen px, arena = floor centre and radius when it is round, else 0; params = (time, combat 0..1, stars on, planet size), color = sector tint
fn sky_material(px: vec2<f32>, cam: vec2<f32>, arena: vec3<f32>, params: vec4<f32>, tint: vec3<f32>) -> vec3<f32> {
    let res = u_screen.resolution;
    let time = params.x;
    // The opaque round floor hides most of the sky; do not pay for it.
    if (arena.z > 0.0 && length((px - arena.xy) / vec2<f32>(arena.z, arena.z * 0.5)) < 0.985) {
        return vec3<f32>(0.0);
    }
    let q = (px + cam * 0.05) / res.y;

    // Nebula: two warped noise fields, dark enough that bullets always win.
    let drift = vec2<f32>(time * 0.004, -time * 0.002);
    let warp = vec2<f32>(fbm(q * 1.7 + drift), fbm(q * 1.7 + 19.0 - drift));
    let n1 = fbm(q * 2.1 + warp * 1.6);
    let n2 = fbm(q * 3.4 - warp * 1.2 + 31.0);
    let cloud = smoothstep(0.42, 0.86, n1);
    let veil = smoothstep(0.46, 0.90, n2);
    var col = vec3<f32>(0.0016, 0.0026, 0.0075);
    col += vec3<f32>(0.010, 0.028, 0.085) * cloud;
    col += mix(vec3<f32>(0.055, 0.012, 0.070), tint * 0.10, 0.55) * veil * (0.35 + cloud);
    col += tint * 0.030 * cloud * veil;
    col *= 0.85 + 0.30 * params.y;

    if (params.z > 0.5) {
        let dust = 1.0 - 0.6 * cloud;
        var st = star_layer(px + cam * 0.03, 46.0, 0.55, 0.75, time) * 0.35;
        st += star_layer(px + cam * 0.09 + 200.0, 118.0, 0.60, 1.15, time) * 0.8;
        st += star_layer(px + cam * 0.18 + 700.0, 300.0, 0.55, 1.9, time) * 1.5;
        col += vec3<f32>(0.78, 0.88, 1.0) * st * dust;
    }

    // Pluto: a shaded sphere with terrain, terminator, atmosphere and a dusty ring.
    let pr = res.y * params.w;
    let pc = vec2<f32>(res.x * 0.79, res.y * 0.63) - cam * 0.02;
    let l = (px - pc) / pr;
    let light = normalize(vec3<f32>(-0.62, 0.55, 0.50));
    let r2 = dot(l, l);
    let aa = 1.5 / pr;
    let rlen = sqrt(r2);
    if (rlen < 2.4) {
        // Ring plane: tilt, then squash the short axis.
        let rl = vec2<f32>(l.x * 0.955 + l.y * 0.295, (l.y * 0.955 - l.x * 0.295) / 0.24);
        let rr = length(rl);
        var ring = smoothstep(1.34, 1.42, rr) * (1.0 - smoothstep(1.96, 2.10, rr));
        ring *= 0.35 + 0.65 * vnoise(vec2<f32>(rr * 26.0, 3.0));
        ring *= 1.0 - 0.8 * smoothstep(0.02, 0.05, 0.05 - abs(rr - 1.70));
        let ring_front = rl.y < 0.0;
        let body = 1.0 - smoothstep(1.0 - aa, 1.0 + aa, rlen);
        // The planet's shadow falls across the far side of the ring.
        let shade = 1.0 - 0.85 * smoothstep(0.25, -0.05, abs(dot(l, vec2<f32>(0.66, 0.75))) - 0.75)
            * step(0.0, dot(l, vec2<f32>(0.75, -0.66)));
        let ring_col = vec3<f32>(0.21, 0.17, 0.14) * ring * shade;
        if (body > 0.0) {
            let nz = sqrt(max(1.0 - r2, 0.0));
            let n = vec3<f32>(l, nz);
            // Tilted, slowly rotating surface coordinates.
            let ax = vec3<f32>(n.x * 0.94 + n.y * 0.34, n.y * 0.94 - n.x * 0.34, n.z);
            let lon = atan2(ax.x, ax.z) + time * 0.006;
            let uv = vec2<f32>(lon * 1.9, ax.y * 2.4);
            let w = fbm(uv * 1.6 + 5.0);
            let terrain = fbm(uv * 2.2 + w * 1.8);
            let ice = smoothstep(0.50, 0.68, fbm(uv * 0.95 + 40.0 + w * 0.7));
            var albedo = mix(vec3<f32>(0.13, 0.065, 0.045), vec3<f32>(0.46, 0.32, 0.23), smoothstep(0.25, 0.75, terrain));
            albedo = mix(albedo, vec3<f32>(0.78, 0.70, 0.62), ice * 0.8);
            // Scattered shallow craters
            let cid = floor(uv * 2.3);
            let ch = hash21(cid);
            let cr = fract(uv * 2.3) - 0.3 - 0.4 * vec2<f32>(hash21(cid + 5.1), hash21(cid + 9.4));
            let cd = length(cr) / (0.05 + 0.20 * ch * ch);
            albedo *= 1.0 - 0.22 * (1.0 - smoothstep(0.55, 1.0, cd)) * step(0.62, ch);
            let relief = (fbm(uv * 4.6 + vec2<f32>(0.10, -0.08)) - fbm(uv * 4.6)) * 1.8;
            let ndl = dot(n, light) + relief * 0.35;
            let day = smoothstep(-0.10, 0.75, ndl);
            var surf = albedo * (day * 0.62 + 0.006);
            let fres = pow(1.0 - nz, 3.0);
            surf += vec3<f32>(0.20, 0.36, 0.62) * fres * smoothstep(-0.35, 0.6, dot(n, light)) * 0.75;
            col = mix(col, surf, body);
        }
        // Atmosphere glow just outside the lit limb.
        let halo = exp(-max(rlen - 1.0, 0.0) * 15.0) * (1.0 - body);
        col += vec3<f32>(0.10, 0.22, 0.46) * halo * smoothstep(-0.5, 0.9, dot(normalize(l + 1e-5), light.xy)) * 0.5;
        if (ring_front || rlen > 1.0) {
            col = mix(col, ring_col, ring * 0.62 * select(1.0 - body, 1.0, ring_front));
        }
    }
    return col;
}

/// Signed distance to the arena edge in room radii, negative inside. shape: 0 circle, 1 donut, 2 cross, 3 diamond.
fn arena_sd(w: vec2<f32>, shape: f32) -> f32 {
    let d = length(w);
    if (shape < 0.5) {
        return d - 1.0;
    }
    if (shape < 1.5) {
        return max(d - 1.0, 0.40 - d);
    }
    let a = abs(w);
    if (shape < 2.5) {
        let v = max(a.x - 0.46, a.y - 1.0);
        let h = max(a.x - 1.0, a.y - 0.46);
        return min(v, h);
    }
    return (a.x + a.y - ROOT2) / ROOT2;
}

/// Hex cell lookup: xy = cell centre, z = distance to the nearest edge (0 at the edge).
fn hex_cell(p: vec2<f32>) -> vec3<f32> {
    let s = vec2<f32>(1.0, 1.7320508);
    let h = s * 0.5;
    let a = p - s * floor(p / s) - h;
    let b = (p - h) - s * floor((p - h) / s) - h;
    let g = select(b, a, dot(a, a) < dot(b, b));
    let q = abs(g);
    return vec3<f32>(p - g, 0.5 - max(dot(q, vec2<f32>(0.5, 0.8660254)), q.x));
}

// p0 = arena centre, p1 = screen radii, params = (time, shape, rim pulse, seed), color.rgb = accent
fn floor_material(px: vec2<f32>, p0: vec2<f32>, p1: vec2<f32>, params: vec4<f32>, accent: vec3<f32>) -> vec4<f32> {
    let time = params.x;
    // Shapes from 10 up are card miniatures: brighter plates and a slimmer rim.
    let mini = step(9.5, params.y);
    let shape = params.y - 10.0 * mini;
    let e = (px - p0) / p1 * ROOT2;
    let w = vec2<f32>(e.x + e.y, e.y - e.x) * 0.5;
    let sd = arena_sd(w, shape);
    let aa = ROOT2 / p1.y;
    let inside = 1.0 - smoothstep(-aa * 0.5, aa * 0.5, sd);

    // Side wall: the floor shape swept downwards on screen.
    var wall = 0.0;
    var wall_t = 0.0;
    if (inside < 1.0) {
        for (var i = 1; i <= 5; i = i + 1) {
            let t = f32(i) / 5.0;
            let up = t * WALL_DEPTH * ROOT2 * 0.5;
            let c = 1.0 - smoothstep(-aa * 0.5, aa * 0.5, arena_sd(w + vec2<f32>(up, up), shape));
            if (c > wall) {
                wall = c;
                wall_t = t;
            }
        }
    }

    // Plates
    let cell = hex_cell(w * 8.0);
    let ch = hash21(cell.xy + params.w * 17.0);
    let edge_px = cell.z / 8.0 / aa;
    let groove = 1.0 - smoothstep(0.4, 1.9, edge_px);
    let bevel = (1.0 - smoothstep(2.4, 5.5, edge_px)) * (1.0 - groove);
    let grime = fbm(w * 9.0 + params.w);
    let brushed = vnoise(vec2<f32>(e.x * 90.0, e.y * 7.0));
    let d = length(w);

    var base = mix(vec3<f32>(0.0125, 0.0165, 0.0245), vec3<f32>(0.0200, 0.0262, 0.0380), ch);
    base *= 0.74 + 0.42 * grime + 0.08 * brushed;
    base = mix(base, base * (0.6 + accent * 1.3), 0.35);
    // Light falls from the upper left, pooling gently around the middle.
    base *= 1.22 - 0.42 * smoothstep(0.0, 1.05, length(w - vec2<f32>(-0.15, 0.25)));
    // A darker sub-panel inside some plates breaks up the pattern.
    if (ch > 0.80) {
        let inner = smoothstep(9.0, 10.5, edge_px) - smoothstep(10.5, 12.0, edge_px);
        base *= 1.0 - 0.30 * inner;
    }
    base *= 1.0 - 0.42 * groove;
    base += vec3<f32>(0.0045, 0.0060, 0.0088) * bevel;
    // Contact shade toward the rim
    base *= 0.52 + 0.48 * smoothstep(0.0, 0.16, -sd);

    var glow = 0.0;
    // Inlaid rings
    let ring_r = select(0.34, 0.48, shape > 0.5 && shape < 1.5);
    let ring_a = abs(d - ring_r) / aa;
    let ring_b = abs(d - 0.72) / aa;
    let ang = atan2(w.y, w.x);
    let dash = smoothstep(0.42, 0.46, abs(fract(ang * 24.0 / 6.2831853) - 0.5) + 0.12);
    glow += (1.0 - smoothstep(0.4, 1.4, ring_a)) * 0.13;
    glow += (1.0 - smoothstep(0.4, 1.3, ring_b)) * 0.08 * (1.0 - dash);
    // Eight light channels with energy running outward
    let seg = 6.2831853 / 8.0;
    let ca = (fract(ang / seg + 0.5) - 0.5) * seg;
    let off = abs(sin(ca)) * d / aa;
    let lane = smoothstep(ring_r + 0.03, ring_r + 0.05, d) * (1.0 - smoothstep(0.90, 0.92, d));
    let run = pow(0.5 + 0.5 * cos((d * 2.2 - time * 0.22) * 6.2831853), 14.0);
    glow += (1.0 - smoothstep(0.6, 1.7, off)) * lane * (0.07 + 0.42 * run);
    glow += exp(-off * 0.16) * lane * run * 0.10;
    // A slow scan crosses the plate seams
    let scan = pow(0.5 + 0.5 * cos((d - time * 0.10) * 6.2831853), 30.0);
    glow += groove * scan * 0.16;
    // A few plates breathe
    let breathe = step(0.965, ch) * (0.5 + 0.5 * sin(time * 0.9 + ch * 700.0));
    glow += breathe * smoothstep(2.0, 9.0, edge_px) * 0.035;
    // Centre emblem: a fine three-part reticle engraved in the plates
    if (shape < 0.5 || shape > 1.5) {
        let ta = (fract(ang / 2.0943951 + 0.08) - 0.5) * 2.0943951;
        let arc_gap = 1.0 - smoothstep(0.62, 0.64, abs(ta));
        let pulse = 0.85 + 0.15 * sin(time * 1.2);
        glow += (1.0 - smoothstep(1.4, 2.6, abs(d - 0.185) / aa)) * arc_gap * 0.085 * pulse;
        glow += (1.0 - smoothstep(0.5, 1.6, abs(d - 0.165) / aa)) * arc_gap * 0.06;
        glow += (1.0 - smoothstep(0.5, 1.7, abs(sin(ta)) * d / aa)) * smoothstep(0.200, 0.205, d) * (1.0 - smoothstep(0.268, 0.273, d)) * 0.08 * pulse;
        glow += (1.0 - smoothstep(0.6, 1.8, abs(d - 0.06) / aa)) * 0.06;
        glow += (1.0 - smoothstep(0.6, 1.8, abs(d - 0.29) / aa)) * 0.09;
        glow += exp(-d * d * 90.0) * 0.05;
    }

    var top = base + accent * glow;
    // Rim: metal kerb, then a bright light strip
    top *= 1.0 + 1.6 * mini;
    let rim_px = -sd / aa * (1.0 + 1.8 * mini);
    let kerb = 1.0 - smoothstep(11.0, 12.5, rim_px);
    let kerb_notch = step(0.5, fract(ang * 48.0 / 6.2831853));
    top = mix(top, vec3<f32>(0.036, 0.046, 0.064) * (0.8 + 0.25 * kerb_notch) + accent * 0.018, kerb * 0.9);
    let strip = (1.0 - smoothstep(0.8, 2.6, abs(rim_px - 3.0)));
    top += accent * (strip * (0.75 + 1.1 * params.z) + exp(-max(rim_px - 3.0, 0.0) * 0.11) * (0.030 + 0.10 * params.z));

    // Wall: dark metal, light seam near the top, fading out below
    let seam = 1.0 - smoothstep(0.0, 0.12, abs(wall_t - 0.4));
    var side = vec3<f32>(0.0105, 0.0135, 0.0205) * (1.15 - 0.8 * wall_t) * (0.8 + 0.3 * kerb_notch);
    side += accent * seam * 0.05;

    let col = mix(side, top, inside);
    return vec4<f32>(col, max(inside, wall));
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    var cov = 0.0;
    let p = in.world_pos;

    if (in.kind == 5u) {
        return vec4<f32>(sky_material(p, in.p0, vec3<f32>(in.p1, in.color.a), in.params, in.color.rgb), 1.0);
    }
    if (in.kind == 7u) {
        let d = length((p - in.p0) / in.p1);
        let dark = smoothstep(0.18, 0.82, d) * in.color.a;
        return vec4<f32>(0.0, 0.001, 0.004, dark);
    }
    if (in.kind >= 10u) {
        let v = vfx_material(in);
        if (v.a <= 0.002) {
            discard;
        }
        return v;
    }
    if (in.kind == 6u) {
        let f = floor_material(p, in.p0, in.p1, in.params, in.color.rgb);
        if (f.a <= 0.002) {
            discard;
        }
        return f;
    }

    if (in.kind == 0u) {
        let local = rot2_cs(p - in.p0, in.aux0.x, in.aux0.y);
        let r = max(abs(in.p1), vec2<f32>(0.25));
        let q = local / r;
        let k1 = length(q);
        let softness = in.params.z;

        if (softness > 1.0) {
            // Radial power falloff glow matching Python `(1 - r)^p`
            cov = pow(clamp(1.0 - k1, 0.0, 1.0), softness);
        } else {
            let k2 = length(q / r);
            var d = -min(r.x, r.y);
            if (k1 > 1e-4 && k2 > 1e-5) {
                d = (k1 * (k1 - 1.0)) / k2;
            }
            let stroke = in.params.y;
            if (stroke > 0.0) {
                d = abs(d) - stroke * 0.5;
            }
            let aa = max(0.65, softness);
            cov = clamp(0.5 - d / aa, 0.0, 1.0);
        }
    } else if (in.kind == 1u) {
        let d = sd_segment(p, in.p0, in.p1) - abs(in.params.x);
        let aa = max(0.65, in.params.y);
        cov = clamp(0.5 - d / aa, 0.0, 1.0);
    } else if (in.kind == 2u) {
        let local = rot2_cs(p - in.p0, in.aux0.x, in.aux0.y);
        let rad = min(max(in.params.y, 0.0), min(in.p1.x, in.p1.y));
        let q = abs(local) - in.p1 + vec2<f32>(rad);
        var d = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - rad;
        let stroke = in.params.z;
        if (stroke > 0.0) {
            d = abs(d) - stroke * 0.5;
        }
        let aa = max(0.65, in.params.w);
        cov = clamp(0.5 - d / aa, 0.0, 1.0);
    } else if (in.kind == 3u) {
        let ay = select(in.params.w, 1.0, in.params.w <= 0.0);
        let local = vec2<f32>(p.x - in.p0.x, (p.y - in.p0.y) / ay);
        let radius = max(abs(in.p1.x), 0.5);
        let half_thick = max(abs(in.p1.y), 0.5);
        let tau = 6.283185307;
        let sweep = clamp(abs(in.params.y), 0.0, tau);
        let pr = rot2_cs(local, in.aux0.x, in.aux0.y);
        let rlen = length(pr);
        let half_sw = sweep * 0.5;
        let ang = abs(atan2(pr.y, pr.x));
        let end_dir = vec2<f32>(in.aux0.z, in.aux0.w);

        var d = 0.0;
        if (in.params.z > 0.5) {
            // Filled wedge sector
            if (sweep >= tau - 1e-3) {
                d = rlen - radius;
            } else {
                let pm = vec2<f32>(pr.x, abs(pr.y));
                let radial_d = rlen - radius;
                let line_d = length(pm - end_dir * clamp(dot(pm, end_dir), 0.0, radius));
                let inside = ang <= half_sw && rlen <= radius;
                // Outside the wedge the straight edges are nearest, beyond the rim the arc is.
                d = select(select(line_d, radial_d, ang <= half_sw), max(radial_d, -line_d), inside);
            }
        } else {
            // Ring arc
            if (sweep >= tau - 1e-3 || ang <= half_sw) {
                d = abs(rlen - radius) - half_thick;
            } else {
                let ep = end_dir * radius;
                let pm = vec2<f32>(pr.x, abs(pr.y));
                d = length(pm - ep) - half_thick;
            }
        }
        // Account for vertical ellipse foreshortening on AA
        let d_px = d * min(1.0, ay);
        cov = clamp(0.5 - d_px / 0.75, 0.0, 1.0);
    } else {
        let p2 = in.params.xy;
        let e0 = in.p1 - in.p0;
        let e1 = p2 - in.p1;
        let e2 = in.p0 - p2;
        let v0 = p - in.p0;
        let v1 = p - in.p1;
        let v2 = p - p2;
        let pq0 = v0 - e0 * clamp(dot(v0, e0) * in.aux0.x, 0.0, 1.0);
        let pq1 = v1 - e1 * clamp(dot(v1, e1) * in.aux0.y, 0.0, 1.0);
        let pq2 = v2 - e2 * clamp(dot(v2, e2) * in.aux0.z, 0.0, 1.0);
        let s = in.aux0.w;
        let d0 = vec2<f32>(dot(pq0, pq0), s * (v0.x * e0.y - v0.y * e0.x));
        let d1 = vec2<f32>(dot(pq1, pq1), s * (v1.x * e1.y - v1.y * e1.x));
        let d2 = vec2<f32>(dot(pq2, pq2), s * (v2.x * e2.y - v2.y * e2.x));
        let dm = min(min(d0, d1), d2);
        let aa = max(0.65, in.params.z);
        if (dm.x >= aa * aa) {
            if (dm.y <= 0.0) {
                discard;
            }
            cov = 1.0;
        } else {
            let d = -sqrt(dm.x) * sign(dm.y);
            cov = clamp(0.5 - d / aa, 0.0, 1.0);
        }
    }

    let alpha = cov * in.color.a;
    if (alpha <= 0.001) {
        discard;
    }
    return vec4<f32>(in.color.rgb, alpha);
}
