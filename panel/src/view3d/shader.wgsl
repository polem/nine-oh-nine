struct Globals {
    view_proj: mat4x4<f32>,
    light_vp: mat4x4<f32>,
    eye: vec4<f32>,
    key_dir: vec4<f32>,
    fill_dir: vec4<f32>,
    tuning: vec4<f32>,
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var panel_tex: texture_2d<f32>;
@group(0) @binding(2) var linear_sampler: sampler;
@group(0) @binding(3) var display_tex: texture_2d<f32>;
@group(0) @binding(4) var shadow_tex: texture_depth_2d;
@group(0) @binding(5) var shadow_sampler: sampler_comparison;

struct VIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) params: vec4<f32>,
};

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) params: vec4<f32>,
    @location(5) shadow: vec4<f32>,
};

@vertex
fn vs_shadow(v: VIn) -> @builtin(position) vec4<f32> {
    return g.light_vp * vec4<f32>(v.pos, 1.0);
}

@vertex
fn vs_main(v: VIn) -> VOut {
    var out: VOut;
    out.clip = g.view_proj * vec4<f32>(v.pos, 1.0);
    out.world = v.pos;
    out.normal = v.normal;
    out.color = v.color;
    out.uv = v.uv;
    out.params = v.params;
    out.shadow = g.light_vp * vec4<f32>(v.pos, 1.0);
    return out;
}

fn hash21(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453123);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn sd_round_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r, r);
    return length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn shadow_factor(world: vec3<f32>, normal: vec3<f32>) -> f32 {
    let p = g.light_vp * vec4<f32>(world + normal * 0.8, 1.0);
    let ndc = p.xyz / p.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z > 1.0) {
        return 1.0;
    }
    let texel = 1.0 / 2048.0;
    let bias = g.tuning.y;
    var lit = 0.0;
    for (var dy = -2; dy <= 2; dy = dy + 1) {
        for (var dx = -2; dx <= 2; dx = dx + 1) {
            let offset = vec2<f32>(f32(dx), f32(dy)) * texel * 1.55;
            lit = lit + textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + offset, ndc.z - bias);
        }
    }
    return lit / 25.0;
}

fn wood_color(world: vec3<f32>) -> vec3<f32> {
    let warp = vnoise(vec2<f32>(world.x * 0.045, world.z * 0.012)) * 4.6
        + vnoise(vec2<f32>(world.x * 0.17, world.z * 0.038)) * 0.9;
    let broad = 0.5 + 0.5 * sin(world.x * 0.21 + warp + world.z * 0.011);
    let fine = 0.5 + 0.5 * sin(world.x * 0.67 + warp * 2.4 + world.z * 0.028);
    let pores = vnoise(vec2<f32>(world.x * 1.1, world.z * 0.075));
    let dark = smoothstep(0.56, 0.8, vnoise(vec2<f32>(world.x * 0.29 + warp * 0.55, world.z * 0.02)));
    let base = mix(vec3<f32>(0.042, 0.017, 0.0065), vec3<f32>(0.155, 0.068, 0.030), clamp(broad * 0.72 + 0.28, 0.0, 1.0));
    var c = base * (0.64 + 0.5 * fine + 0.22 * pores);
    c = mix(c, c * 0.42, dark * 0.64);
    return c;
}

fn stage_color(world: vec3<f32>) -> vec3<f32> {
    let xz = world.xz;
    let centered = (xz - vec2<f32>(0.0, 8.0)) / vec2<f32>(900.0, 650.0);
    let radial = length(centered);
    let vignette = 1.0 - smoothstep(0.45, 1.35, radial);
    var c = mix(vec3<f32>(0.0075, 0.0085, 0.012), vec3<f32>(0.038, 0.042, 0.054), vignette);

    // A warm pool of light spilling in from the upper-left, and a faint cool kicker on the right.
    let warm_d = (xz - vec2<f32>(-390.0, -160.0)) / vec2<f32>(720.0, 520.0);
    c += vec3<f32>(0.028, 0.018, 0.012) * exp(-dot(warm_d, warm_d));
    let cool_d = (xz - vec2<f32>(520.0, 240.0)) / vec2<f32>(520.0, 400.0);
    c += vec3<f32>(0.0035, 0.007, 0.014) * exp(-dot(cool_d, cool_d));

    // Fine grain so the backdrop reads as a physical tabletop rather than flat colour.
    let grain = hash21(floor(xz * 1.35)) - 0.5;
    c += grain * 0.0032;

    let d = sd_round_box(xz, vec2<f32>(702.0, 440.0), 20.0);
    let contact = 1.0 - smoothstep(-18.0, 128.0, d);
    c *= mix(1.0, 0.28, contact * 0.96);

    let lit = shadow_factor(world, vec3<f32>(0.0, 1.0, 0.0));
    c *= mix(0.36, 1.0, lit);
    return c;
}

@fragment
fn fs_main(in: VOut) -> @location(0) vec4<f32> {
    let kind = in.params.x;
    let gloss = in.params.y;
    let emissive = in.params.z;
    let ao = in.params.w;

    if (kind > 2.5 && kind < 3.5) {
        return vec4<f32>(stage_color(in.world), 1.0);
    }

    var base = in.color;
    if (kind > 0.5 && kind < 1.5) {
        let ink = textureSample(panel_tex, linear_sampler, in.uv);
        // Painted steel is slightly dirtier and darker where it meets the wooden cheeks and chassis.
        let edge = min(min(in.uv.x, 1.0 - in.uv.x), min(in.uv.y, 1.0 - in.uv.y));
        let grime = 0.972 + 0.028 * smoothstep(0.0, 0.035, edge) + (vnoise(in.world.xz * 0.045) - 0.5) * 0.018;
        base = (base * (1.0 - ink.a) + ink.rgb) * grime;
    } else if (kind > 1.5 && kind < 2.5) {
        base = textureSample(display_tex, linear_sampler, in.uv).rgb;
    } else if (kind > 3.5 && kind < 4.5) {
        base = wood_color(in.world);
    }

    let n = normalize(in.normal);
    let view_dir = normalize(g.eye.xyz - in.world);
    let key_dir = normalize(g.key_dir.xyz);
    let fill_dir = normalize(g.fill_dir.xyz);
    let fill_col = vec3<f32>(0.55, 0.67, 0.88);

    let ndl_key = max(dot(n, key_dir), 0.0);
    let ndl_fill = max(dot(n, fill_dir), 0.0);
    let shadow = shadow_factor(in.world, n);
    let key = ndl_key * mix(0.1, 1.0, shadow);

    let hemi = mix(vec3<f32>(0.115, 0.125, 0.155), vec3<f32>(0.33, 0.32, 0.275), n.y * 0.5 + 0.5);
    var color = base * (hemi * ao * 0.82 + vec3<f32>(1.0, 0.94, 0.73) * key * 1.08 + fill_col * ndl_fill * 0.26 * ao);

    let half_dir = normalize(key_dir + view_dir);
    let spec_power = mix(18.0, 220.0, gloss);
    let spec = pow(max(dot(n, half_dir), 0.0), spec_power) * gloss * 1.15 * key;
    color += vec3<f32>(1.0, 0.965, 0.9) * spec;

    // A broad, soft sheen on the curved tops of keys and knobs.
    let rim = pow(1.0 - max(dot(n, view_dir), 0.0), 3.0) * gloss * 0.12;
    color += vec3<f32>(0.62, 0.68, 0.8) * rim * ao;

    if (kind > 1.5 && kind < 2.5) {
        // The glass glows from within; a faint reflection sits over the burgundy surface.
        color = base * 1.55 + vec3<f32>(0.035, 0.012, 0.012) * (1.0 - in.uv.y * 0.75) * 0.45;
        let sheen = smoothstep(0.22, 0.0, in.uv.y + in.uv.x * 0.22);
        color += vec3<f32>(0.075, 0.085, 0.11) * sheen * 0.5;
    } else {
        color += base * emissive * 1.35;
    }

    // ACES-style shoulder keeps the cream panel from clipping while LEDs punch through.
    color = color * 1.06;
    color = clamp((color * (2.51 * color + 0.03)) / (color * (2.43 * color + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(color, 1.0);
}

@fragment
fn fs_glow(in: VOut) -> @location(0) vec4<f32> {
    let p = in.uv * 2.0 - 1.0;
    let d = length(p);
    let falloff = pow(clamp(1.0 - d, 0.0, 1.0), 2.4);
    let strength = falloff * in.params.w;
    if (strength < 0.0015) {
        discard;
    }
    return vec4<f32>(in.color * strength, strength);
}
