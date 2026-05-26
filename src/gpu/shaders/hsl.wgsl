// Per-hue HSL adjustment.
// 8 hue buckets: red(0), orange(1), yellow(2), green(3),
//                cyan(4), blue(5), purple(6), magenta(7)

struct HslParams {
    hue: array<f32, 8>,        // -180 to 180
    saturation: array<f32, 8>, // -100 to 100
    luminance: array<f32, 8>,  // -100 to 100
}

@group(0) @binding(0) var input_tex: texture_2d<f32>;
@group(0) @binding(1) var output_tex: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var<storage, read> params: HslParams;

fn rgb_to_hsl(r: f32, g: f32, b: f32) -> vec3<f32> {
    let max_v = max(r, max(g, b));
    let min_v = min(r, min(g, b));
    let l = (max_v + min_v) / 2.0;

    if max_v == min_v {
        return vec3<f32>(0.0, 0.0, l);
    }

    let d = max_v - min_v;
    let s = select(d / (2.0 - max_v - min_v), d / (max_v + min_v), l > 0.5);

    var h: f32;
    if max_v == r {
        h = ((g - b) / d + select(6.0, 0.0, g >= b)) / 6.0;
    } else if max_v == g {
        h = ((b - r) / d + 2.0) / 6.0;
    } else {
        h = ((r - g) / d + 4.0) / 6.0;
    }

    return vec3<f32>(h, s, l);
}

fn hue_to_rgb(p: f32, q: f32, t_in: f32) -> f32 {
    var t = t_in;
    if t < 0.0 { t += 1.0; }
    if t > 1.0 { t -= 1.0; }
    if t < 1.0 / 6.0 { return p + (q - p) * 6.0 * t; }
    if t < 1.0 / 2.0 { return q; }
    if t < 2.0 / 3.0 { return p + (q - p) * (2.0 / 3.0 - t) * 6.0; }
    return p;
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> vec3<f32> {
    if s == 0.0 { return vec3<f32>(l, l, l); }
    let q = select(l + s - l * s, l * (1.0 + s), l < 0.5);
    let p = 2.0 * l - q;
    return vec3<f32>(
        hue_to_rgb(p, q, h + 1.0 / 3.0),
        hue_to_rgb(p, q, h),
        hue_to_rgb(p, q, h - 1.0 / 3.0),
    );
}

fn hue_to_bucket(h: f32) -> u32 {
    let deg = h * 360.0;
    if deg < 22.5 { return 0u; }
    if deg < 67.5 { return 1u; }
    if deg < 112.5 { return 2u; }
    if deg < 157.5 { return 3u; }
    if deg < 202.5 { return 4u; }
    if deg < 247.5 { return 5u; }
    if deg < 292.5 { return 6u; }
    if deg < 337.5 { return 7u; }
    return 0u;
}

@compute @workgroup_size(8, 8)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = textureDimensions(input_tex);
    if gid.x >= size.x || gid.y >= size.y { return; }

    let coords = vec2<i32>(i32(gid.x), i32(gid.y));
    let color_in = textureLoad(input_tex, coords, 0).rgb;
    let hsl = rgb_to_hsl(color_in.r, color_in.g, color_in.b);
    let bucket = hue_to_bucket(hsl.x);

    var h = fract(hsl.x + params.hue[bucket] / 360.0);
    var s = clamp(hsl.y * (1.0 + params.saturation[bucket] / 100.0), 0.0, 1.0);
    var l = clamp(hsl.z + params.luminance[bucket] / 200.0, 0.0, 1.0);

    let color_out = hsl_to_rgb(h, s, l);
    textureStore(output_tex, coords, vec4<f32>(clamp(color_out, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
}
