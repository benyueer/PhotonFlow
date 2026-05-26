// Uses 256-entry 1D LUTs stored in a storage buffer
// (4 x 256 x 4 = 4096 bytes exceeds typical uniform limit)

struct CurvesData {
    rgb_lut: array<f32, 256>,
    red_lut: array<f32, 256>,
    green_lut: array<f32, 256>,
    blue_lut: array<f32, 256>,
}

@group(0) @binding(0) var input_tex: texture_2d<f32>;
@group(0) @binding(1) var output_tex: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var<storage, read> curves: CurvesData;

@compute @workgroup_size(8, 8)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = textureDimensions(input_tex);
    if gid.x >= size.x || gid.y >= size.y { return; }

    let coords = vec2<i32>(i32(gid.x), i32(gid.y));
    var color = textureLoad(input_tex, coords, 0).rgb;

    // First apply per-channel LUTs, then the RGB master LUT
    // (matches CPU implementation: channel_lut[rgb_lut[input]])
    let r_idx = u32(clamp(color.r * 255.0, 0.0, 255.0));
    let g_idx = u32(clamp(color.g * 255.0, 0.0, 255.0));
    let b_idx = u32(clamp(color.b * 255.0, 0.0, 255.0));

    let r_after_channel = curves.red_lut[r_idx];
    let g_after_channel = curves.green_lut[g_idx];
    let b_after_channel = curves.blue_lut[b_idx];

    color.r = curves.rgb_lut[u32(clamp(r_after_channel * 255.0, 0.0, 255.0))];
    color.g = curves.rgb_lut[u32(clamp(g_after_channel * 255.0, 0.0, 255.0))];
    color.b = curves.rgb_lut[u32(clamp(b_after_channel * 255.0, 0.0, 255.0))];

    textureStore(output_tex, coords, vec4<f32>(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
}
