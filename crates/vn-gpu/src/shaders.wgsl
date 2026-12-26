struct Globals {
    viewport: vec2<f32>,
    target_is_srgb: u32,
    _pad: u32,
};

@group(0) @binding(0)
var<uniform> globals: Globals;

fn srgb_chan_to_linear(c: f32) -> f32 {
    if (c <= 0.04045) {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

fn to_target_rgb(rgb: vec3<f32>) -> vec3<f32> {
    if (globals.target_is_srgb == 1u) {
        return vec3<f32>(
            srgb_chan_to_linear(rgb.r),
            srgb_chan_to_linear(rgb.g),
            srgb_chan_to_linear(rgb.b),
        );
    }
    return rgb;
}

fn to_clip(pos: vec2<f32>) -> vec4<f32> {
    let ndc_x = (pos.x / globals.viewport.x) * 2.0 - 1.0;
    let ndc_y = 1.0 - (pos.y / globals.viewport.y) * 2.0;
    return vec4<f32>(ndc_x, ndc_y, 0.0, 1.0);
}

fn sd_round_rect(p: vec2<f32>, half_size: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - (half_size - vec2<f32>(r));
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// ---------------------------------------------------------------------------
// Pipeline 1: Instanced SDF rounded rects (shadow + gradient + border + rule)
// ---------------------------------------------------------------------------

struct RectIn {
    @builtin(vertex_index) vid: u32,
    @location(0) rect: vec4<f32>,         // x, y, w, h
    @location(1) params: vec4<f32>,       // radius, border_w, inner_inset, shadow_blur
    @location(2) colors: vec4<u32>,       // packed RGBA8: fill_top, fill_bot, border, inner_rule
    @location(3) extra: vec2<u32>,        // packed RGBA8 shadow, f32 bitcast shadow_offset_y
};

struct RectOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) world: vec2<f32>,
    @location(1) rect: vec4<f32>,
    @location(2) params: vec4<f32>,
    @location(3) @interpolate(flat) colors: vec4<u32>,
    @location(4) @interpolate(flat) shadow_c: u32,
    @location(5) shadow_offset_y: f32,
};

fn unit_quad(vid: u32) -> vec2<f32> {
    switch (vid) {
        case 0u: { return vec2<f32>(0.0, 0.0); }
        case 1u: { return vec2<f32>(1.0, 0.0); }
        case 2u: { return vec2<f32>(0.0, 1.0); }
        case 3u: { return vec2<f32>(0.0, 1.0); }
        case 4u: { return vec2<f32>(1.0, 0.0); }
        default: { return vec2<f32>(1.0, 1.0); }
    }
}

@vertex
fn vs_rect(in: RectIn) -> RectOut {
    let uv = unit_quad(in.vid);
    let blur = in.params.w;
    let off_y = bitcast<f32>(in.extra.y);
    let pad_x = max(2.0, blur + 1.0);
    let pad_top = max(2.0, blur + 1.0 - min(off_y, 0.0));
    let pad_bot = max(2.0, blur + 1.0 + max(off_y, 0.0));
    let x = in.rect.x - pad_x + uv.x * (in.rect.z + pad_x * 2.0);
    let y = in.rect.y - pad_top + uv.y * (in.rect.w + pad_top + pad_bot);
    var out: RectOut;
    out.pos = to_clip(vec2<f32>(x, y));
    out.world = vec2<f32>(x, y);
    out.rect = in.rect;
    out.params = in.params;
    out.colors = in.colors;
    out.shadow_c = in.extra.x;
    out.shadow_offset_y = off_y;
    return out;
}

fn alpha_over(dst: vec4<f32>, src_rgb: vec3<f32>, src_a: f32) -> vec4<f32> {
    let a = clamp(src_a, 0.0, 1.0);
    let out_a = a + dst.a * (1.0 - a);
    if (out_a <= 1e-5) {
        return vec4<f32>(0.0);
    }
    let out_rgb = (src_rgb * a + dst.rgb * dst.a * (1.0 - a)) / out_a;
    return vec4<f32>(out_rgb, out_a);
}

@fragment
fn fs_rect(in: RectOut) -> @location(0) vec4<f32> {
    let hs = in.rect.zw * 0.5;
    let center = in.rect.xy + hs;
    let p = in.world - center;
    let r = clamp(in.params.x, 0.0, min(hs.x, hs.y));
    let bw = in.params.y;
    let inset = in.params.z;
    let blur = in.params.w;
    let off_y = in.shadow_offset_y;

    let fill_top = unpack4x8unorm(in.colors.x);
    let fill_bot = unpack4x8unorm(in.colors.y);
    let border = unpack4x8unorm(in.colors.z);
    let inner_rule = unpack4x8unorm(in.colors.w);
    let shadow = unpack4x8unorm(in.shadow_c);

    let d = sd_round_rect(p, hs, r);
    var col = vec4<f32>(0.0, 0.0, 0.0, 0.0);

    // Soft drop shadow outside the card itself.
    if (shadow.a > 0.0 && blur > 0.0 && d > -0.5) {
        let sd = sd_round_rect(p - vec2<f32>(0.0, off_y), hs, r);
        let t = clamp((blur - max(sd, 0.0)) / blur, 0.0, 1.0);
        let outside = clamp(0.5 + d, 0.0, 1.0);
        let sa = t * t * shadow.a * outside;
        col = alpha_over(col, shadow.rgb, sa);
    }

    // Main vertical-gradient fill.
    let outer_cov = clamp(0.5 - d, 0.0, 1.0);
    if (outer_cov > 0.0) {
        let ty = clamp((in.world.y - in.rect.y) / max(in.rect.w, 1.0), 0.0, 1.0);
        let fill = mix(fill_top, fill_bot, ty);
        col = alpha_over(col, fill.rgb, fill.a * outer_cov);

        // Matching inset double-rule stationery border.
        if (inner_rule.a > 0.0 && inset > 0.0 && hs.x > inset + 2.0 && hs.y > inset + 2.0) {
            let ihs = hs - vec2<f32>(inset);
            let ir = max(r - inset + 1.0, 2.0);
            let id = abs(sd_round_rect(p, ihs, ir)) - 0.5;
            let icov = clamp(0.5 - id, 0.0, 1.0);
            col = alpha_over(col, inner_rule.rgb, inner_rule.a * icov);
        }

        // Uniform SDF rounded outer border.
        if (border.a > 0.0 && bw > 0.0) {
            let inner_cov = clamp(0.5 - (d + bw), 0.0, 1.0);
            let ring_cov = clamp(outer_cov - inner_cov, 0.0, 1.0);
            col = alpha_over(col, border.rgb, border.a * ring_cov);
        }
    }

    if (col.a <= 0.001) {
        discard;
    }
    return vec4<f32>(to_target_rgb(col.rgb), col.a);
}

// ---------------------------------------------------------------------------
// Pipeline 2: Instanced textured quads (RGBA images + R8 shaped text masks)
// ---------------------------------------------------------------------------

@group(1) @binding(0)
var quad_tex: texture_2d<f32>;
@group(1) @binding(1)
var quad_samp: sampler;

struct QuadIn {
    @builtin(vertex_index) vid: u32,
    @location(0) rect: vec4<f32>,   // x, y, w, h
    @location(1) uv: vec4<f32>,     // u0, v0, u1, v1
    @location(2) tint: vec4<f32>,   // sRGB RGBA multiplier
    @location(3) mode: u32,         // 0 = RGBA texture, 1 = R8 alpha mask
};

struct QuadOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) tint: vec4<f32>,
    @location(2) @interpolate(flat) mode: u32,
};

@vertex
fn vs_quad(in: QuadIn) -> QuadOut {
    let corner = unit_quad(in.vid);
    let x = in.rect.x + corner.x * in.rect.z;
    let y = in.rect.y + corner.y * in.rect.w;
    var out: QuadOut;
    out.pos = to_clip(vec2<f32>(x, y));
    out.uv = mix(in.uv.xy, in.uv.zw, corner);
    out.tint = in.tint;
    out.mode = in.mode;
    return out;
}

@fragment
fn fs_quad(in: QuadOut) -> @location(0) vec4<f32> {
    let tex = textureSample(quad_tex, quad_samp, in.uv);
    var col: vec4<f32>;
    if (in.mode == 1u) {
        col = vec4<f32>(in.tint.rgb, in.tint.a * tex.r);
    } else {
        col = tex * in.tint;
    }
    if (col.a <= 0.001) {
        discard;
    }
    return vec4<f32>(to_target_rgb(col.rgb), col.a);
}

// ---------------------------------------------------------------------------
// Pipeline 3: Instanced analytic SDF vector icons (16x16 viewBox)
// ---------------------------------------------------------------------------

struct IconIn {
    @builtin(vertex_index) vid: u32,
    @location(0) geom: vec4<f32>,   // cx, cy, size, icon_id
    @location(1) color: vec4<f32>,  // sRGB RGBA
};

struct IconOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) vb: vec2<f32>,
    @location(1) scale: f32,
    @location(2) @interpolate(flat) icon_id: u32,
    @location(3) color: vec4<f32>,
};

@vertex
fn vs_icon(in: IconIn) -> IconOut {
    let corner = unit_quad(in.vid);
    let pad = 2.0;
    let total = in.geom.z + pad * 2.0;
    let x = in.geom.x - total * 0.5 + corner.x * total;
    let y = in.geom.y - total * 0.5 + corner.y * total;
    let scale = 16.0 / max(in.geom.z, 1.0);
    let vb = vec2<f32>(
        (x - (in.geom.x - in.geom.z * 0.5)) * scale,
        (y - (in.geom.y - in.geom.z * 0.5)) * scale,
    );
    var out: IconOut;
    out.pos = to_clip(vec2<f32>(x, y));
    out.vb = vb;
    out.scale = scale;
    out.icon_id = u32(in.geom.w + 0.5);
    out.color = in.color;
    return out;
}

fn sd_seg(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
    return length(pa - ba * h);
}

fn sd_tri(p: vec2<f32>, p0: vec2<f32>, p1: vec2<f32>, p2: vec2<f32>) -> f32 {
    let d0 = sd_seg(p, p0, p1);
    let d1 = sd_seg(p, p1, p2);
    let d2 = sd_seg(p, p2, p0);
    let edge = min(min(d0, d1), d2);
    let s0 = (p1.x - p0.x) * (p.y - p0.y) - (p1.y - p0.y) * (p.x - p0.x);
    let s1 = (p2.x - p1.x) * (p.y - p1.y) - (p2.y - p1.y) * (p.x - p1.x);
    let s2 = (p0.x - p2.x) * (p.y - p2.y) - (p0.y - p2.y) * (p.x - p2.x);
    let inside = (s0 >= 0.0 && s1 >= 0.0 && s2 >= 0.0) || (s0 <= 0.0 && s1 <= 0.0 && s2 <= 0.0);
    if (inside) {
        return -edge;
    }
    return edge;
}

fn star_pt(i: i32) -> vec2<f32> {
    let ang = -1.5707963 + f32(i) * 0.6283185;
    let rad = select(2.8, 6.2, (i % 2) == 0);
    return vec2<f32>(8.0 + cos(ang) * rad, 8.3 + sin(ang) * rad);
}

fn eval_icon(id: u32, p: vec2<f32>) -> f32 {
    let st = 0.72;
    switch (id) {
        case 0u: { // Coin
            let ring = abs(length(p - vec2<f32>(8.0, 8.0)) - 5.4) - st;
            let stem = sd_seg(p, vec2<f32>(8.0, 4.9), vec2<f32>(8.0, 11.1)) - st * 0.85;
            let top = sd_seg(p, vec2<f32>(6.2, 6.5), vec2<f32>(9.6, 6.5)) - st * 0.85;
            let mid = sd_seg(p, vec2<f32>(6.4, 9.5), vec2<f32>(9.6, 9.5)) - st * 0.85;
            return min(min(ring, stem), min(top, mid));
        }
        case 1u: { // Bolt
            let t1 = sd_tri(p, vec2<f32>(9.4, 1.8), vec2<f32>(3.6, 8.8), vec2<f32>(8.4, 8.8));
            let t2 = sd_tri(p, vec2<f32>(6.6, 14.2), vec2<f32>(12.4, 7.2), vec2<f32>(7.6, 7.2));
            return min(t1, t2);
        }
        case 2u: { // Star
            var d = 100.0;
            for (var i = 0; i < 10; i = i + 1) {
                d = min(d, sd_seg(p, star_pt(i), star_pt((i + 1) % 10)));
            }
            return d - st * 0.82;
        }
        case 3u: { // Moon
            let outer = length(p - vec2<f32>(7.8, 8.2)) - 5.4;
            let cut = length(p - vec2<f32>(10.6, 6.0)) - 4.5;
            return max(outer, -cut);
        }
        case 4u: { // Sun
            var d = length(p - vec2<f32>(8.0, 8.0)) - 2.9;
            for (var i = 0; i < 8; i = i + 1) {
                let ang = f32(i) * 0.7853982;
                let dir = vec2<f32>(cos(ang), sin(ang));
                d = min(d, sd_seg(p, vec2<f32>(8.0) + dir * 4.5, vec2<f32>(8.0) + dir * 6.5) - st * 0.85);
            }
            return d;
        }
        case 5u: { // Save
            let body = abs(sd_round_rect(p - vec2<f32>(8.0, 8.0), vec2<f32>(5.2, 5.3), 1.0)) - st * 0.9;
            let slot = abs(sd_round_rect(p - vec2<f32>(7.6, 4.7), vec2<f32>(2.3, 1.7), 0.3)) - st * 0.72;
            let bay = abs(sd_round_rect(p - vec2<f32>(8.0, 11.1), vec2<f32>(2.6, 2.0), 0.3)) - st * 0.72;
            return min(min(body, slot), bay);
        }
        case 6u: { // Load
            let d0 = sd_seg(p, vec2<f32>(2.4, 4.2), vec2<f32>(6.2, 4.2));
            let d1 = sd_seg(p, vec2<f32>(6.2, 4.2), vec2<f32>(7.8, 5.9));
            let d2 = sd_seg(p, vec2<f32>(7.8, 5.9), vec2<f32>(13.6, 5.9));
            let d3 = sd_seg(p, vec2<f32>(13.6, 5.9), vec2<f32>(13.6, 12.6));
            let d4 = sd_seg(p, vec2<f32>(13.6, 12.6), vec2<f32>(2.4, 12.6));
            let d5 = sd_seg(p, vec2<f32>(2.4, 12.6), vec2<f32>(2.4, 4.2));
            return min(min(min(d0, d1), min(d2, d3)), min(d4, d5)) - st * 0.9;
        }
        case 7u: { // Undo
            let a0 = sd_seg(p, vec2<f32>(5.6, 3.6), vec2<f32>(2.5, 6.6));
            let a1 = sd_seg(p, vec2<f32>(2.5, 6.6), vec2<f32>(5.6, 9.6));
            let shaft = sd_seg(p, vec2<f32>(2.7, 6.6), vec2<f32>(9.6, 6.6));
            var arc = 100.0;
            if (p.x >= 9.4) {
                arc = abs(length(p - vec2<f32>(9.6, 9.6)) - 3.0);
            }
            let tail = sd_seg(p, vec2<f32>(7.0, 12.6), vec2<f32>(9.6, 12.6));
            return min(min(min(a0, a1), min(shaft, arc)), tail) - st * 0.92;
        }
        case 8u: { // Log
            let l0 = sd_seg(p, vec2<f32>(2.8, 4.2), vec2<f32>(13.2, 4.2));
            let l1 = sd_seg(p, vec2<f32>(2.8, 8.0), vec2<f32>(13.2, 8.0));
            let l2 = sd_seg(p, vec2<f32>(2.8, 11.8), vec2<f32>(9.2, 11.8));
            return min(min(l0, l1), l2) - st * 0.95;
        }
        case 9u: { // Auto (Play)
            return sd_tri(p, vec2<f32>(4.4, 2.8), vec2<f32>(12.6, 8.0), vec2<f32>(4.4, 13.2));
        }
        case 10u: { // Skip
            let t1 = sd_tri(p, vec2<f32>(2.2, 3.2), vec2<f32>(8.2, 8.0), vec2<f32>(2.2, 12.8));
            let t2 = sd_tri(p, vec2<f32>(8.0, 3.2), vec2<f32>(14.0, 8.0), vec2<f32>(8.0, 12.8));
            return min(t1, t2);
        }
        default: { // Menu
            let l0 = sd_seg(p, vec2<f32>(2.5, 4.2), vec2<f32>(13.5, 4.2));
            let l1 = sd_seg(p, vec2<f32>(2.5, 8.0), vec2<f32>(13.5, 8.0));
            let l2 = sd_seg(p, vec2<f32>(2.5, 11.8), vec2<f32>(13.5, 11.8));
            return min(min(l0, l1), l2) - st * 0.95;
        }
    }
}

@fragment
fn fs_icon(in: IconOut) -> @location(0) vec4<f32> {
    let d_px = eval_icon(in.icon_id, in.vb) / in.scale;
    let cov = clamp(0.5 - d_px, 0.0, 1.0);
    if (cov <= 0.004) {
        discard;
    }
    return vec4<f32>(to_target_rgb(in.color.rgb), in.color.a * cov);
}
