// Shadow/midtone/highlight zone tinting

struct CGParams {
    shadows_hue: f32,
    shadows_sat: f32,
    midtones_hue: f32,
    midtones_sat: f32,
    highlights_hue: f32,
    highlights_sat: f32,
    balance: f32,
    _pad: f32,
}

@group(0) @binding(0) var input_tex: texture_2d<f32>;
@group(0) @binding(1) var output_tex: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var<uniform> params: CGParams;

fn hue_to_rgb_cg(p: f32, q: f32, t_in: f32) -> f32 {
    var t = t_in;
    if t < 0.0 { t += 1.0; }
    if t > 1.0 { t -= 1.0; }
    if t < 1.0 / 6.0 { return p + (q - p) * 6.0 * t; }
    if t < 1.0 / 2.0 { return q; }
    if t < 2.0 / 3.0 { return p + (q - p) * (2.0 / 3.0 - t) * 6.0; }
    return p;
}

fn hsl_to_rgb_cg(h: f32, s: f32, l: f32) -> vec3<f32> {
    if s == 0.0 { return vec3<f32>(l, l, l); }
    let q = select(l + s - l * s, l * (1.0 + s), l < 0.5);
    let p = 2.0 * l - q;
    return vec3<f32>(
        hue_to_rgb_cg(p, q, h + 1.0 / 3.0),
        hue_to_rgb_cg(p, q, h),
        hue_to_rgb_cg(p, q, h - 1.0 / 3.0),
    );
}

@compute @workgroup_size(8, 8)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = textureDimensions(input_tex);
    if gid.x >= size.x || gid.y >= size.y { return; }

    let coords = vec2<i32>(i32(gid.x), i32(gid.y));
    var color = textureLoad(input_tex, coords, 0).rgb;
    let lum = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));

    let balance_shift = params.balance / 200.0;
    let shadow_end = clamp(0.33 + balance_shift, 0.1, 0.5);
    let highlight_start = clamp(0.67 + balance_shift, 0.5, 0.9);

    var shadow_w = 0.0;
    if lum < shadow_end { shadow_w = 1.0 - lum / shadow_end; }
    var highlight_w = 0.0;
    if lum > highlight_start { highlight_w = (lum - highlight_start) / (1.0 - highlight_start); }
    let midtone_w = 1.0 - shadow_w - highlight_w;

    let sr = hsl_to_rgb_cg(params.shadows_hue / 360.0, params.shadows_sat / 100.0, 0.5);
    let mr = hsl_to_rgb_cg(params.midtones_hue / 360.0, params.midtones_sat / 100.0, 0.5);
    let hr = hsl_to_rgb_cg(params.highlights_hue / 360.0, params.highlights_sat / 100.0, 0.5);

    let strength = 0.3;
    color += (shadow_w * (sr - vec3<f32>(0.5))
            + midtone_w * (mr - vec3<f32>(0.5))
            + highlight_w * (hr - vec3<f32>(0.5))) * strength;

    textureStore(output_tex, coords, vec4<f32>(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
}
