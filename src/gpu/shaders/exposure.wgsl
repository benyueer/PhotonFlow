// include utils inline since WGSL has no #include
fn srgb_to_linear(srgb: vec3<f32>) -> vec3<f32> {
    return select(
        pow((srgb + vec3<f32>(0.055)) / vec3<f32>(1.055), vec3<f32>(2.4)),
        srgb / vec3<f32>(12.92),
        srgb <= vec3<f32>(0.04045)
    );
}

fn linear_to_srgb(lin: vec3<f32>) -> vec3<f32> {
    return select(
        vec3<f32>(1.055) * pow(lin, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055),
        lin * vec3<f32>(12.92),
        lin <= vec3<f32>(0.0031308)
    );
}

fn luminance(color: vec3<f32>) -> f32 {
    return dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn smoothstep_val(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

struct ExposureParams {
    exposure: f32,      // -5.0 to 5.0 EV
    contrast: f32,      // -100 to 100
    highlights: f32,    // -100 to 100
    shadows: f32,       // -100 to 100
    whites: f32,        // -100 to 100
    blacks: f32,        // -100 to 100
    needs_srgb_decode: f32,  // 1.0 = input is sRGB, decode to linear; 0.0 = already linear
    _pad1: f32,
}

@group(0) @binding(0)
var input_tex: texture_2d<f32>;

@group(0) @binding(1)
var output_tex: texture_storage_2d<rgba16float, write>;

@group(0) @binding(2)
var<uniform> params: ExposureParams;

@compute @workgroup_size(8, 8)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = textureDimensions(input_tex);
    if (gid.x >= size.x || gid.y >= size.y) {
        return;
    }

    let coords = vec2<i32>(i32(gid.x), i32(gid.y));
    let srgba = textureLoad(input_tex, coords, 0);
    // Decode sRGB only when this is the first pass reading from the sRGB source.
    // When a prior pass (e.g. white balance) already decoded, values are linear.
    var color = select(srgba.rgb, srgb_to_linear(srgba.rgb), params.needs_srgb_decode > 0.5);
    let alpha = srgba.a;

    // Apply exposure (EV stops)
    let exp_factor = pow(2.0, params.exposure);
    color *= exp_factor;

    // Apply contrast
    let contrast_factor = 1.0 + params.contrast / 100.0;
    color = vec3<f32>(0.5) + (color - vec3<f32>(0.5)) * contrast_factor;

    // Luminance for highlight/shadow masks
    let lum = luminance(color);

    // Highlights: brighten or darken bright areas
    let highlight_mask = smoothstep_val(0.5, 1.0, lum);
    let hl_adj = highlight_mask * params.highlights / 200.0;

    // Shadows: brighten or darken dark areas
    let shadow_mask = 1.0 - smoothstep_val(0.0, 0.5, lum);
    let sh_adj = shadow_mask * params.shadows / 200.0;

    // Whites: push the very brightest values
    let whites_mask = smoothstep_val(0.7, 1.0, lum);
    let wh_adj = whites_mask * params.whites / 200.0;

    // Blacks: push the very darkest values
    let blacks_mask = 1.0 - smoothstep_val(0.0, 0.3, lum);
    let bl_adj = blacks_mask * params.blacks / 200.0;

    color += vec3<f32>(hl_adj + sh_adj + wh_adj + bl_adj);

    // Clamp to non-negative (preserve HDR range for later tone mapping)
    color = max(color, vec3<f32>(0.0));

    textureStore(output_tex, coords, vec4<f32>(color, alpha));
}
