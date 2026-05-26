struct DenoiseParams {
    luminance: f32,   // 0-100
    color: f32,       // 0-100
    detail: f32,      // 0-100
    _pad: f32,
}

@group(0) @binding(0)
var input_tex: texture_2d<f32>;

@group(0) @binding(1)
var output_tex: texture_storage_2d<rgba16float, write>;

@group(0) @binding(2)
var<uniform> params: DenoiseParams;

@compute @workgroup_size(8, 8)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = textureDimensions(input_tex);
    if (gid.x >= size.x || gid.y >= size.y) {
        return;
    }

    let coords = vec2<i32>(i32(gid.x), i32(gid.y));
    let center = textureLoad(input_tex, coords, 0).rgb;
    let center_lum = dot(center, vec3<f32>(0.2126, 0.7152, 0.0722));

    let lum_str = params.luminance / 50.0;
    let col_str = params.color / 50.0;
    let detail = params.detail / 100.0;

    var sum = vec3<f32>(0.0);
    var weight_sum = 0.0;

    for (var dy = -2; dy <= 2; dy++) {
        for (var dx = -2; dx <= 2; dx++) {
            let sx = clamp(i32(gid.x) + dx, 0, i32(size.x) - 1);
            let sy = clamp(i32(gid.y) + dy, 0, i32(size.y) - 1);
            let sample_c = textureLoad(input_tex, vec2<i32>(sx, sy), 0).rgb;
            let sample_lum = dot(sample_c, vec3<f32>(0.2126, 0.7152, 0.0722));

            let spatial = exp(-f32(dx * dx + dy * dy) / 4.0);
            let lum_diff = center_lum - sample_lum;
            let range = exp(-lum_diff * lum_diff / (2.0 * lum_str * lum_str + 0.001));
            let col_diff = abs(center.r - sample_c.r) + abs(center.g - sample_c.g) + abs(center.b - sample_c.b);
            let col_range = exp(-col_diff * col_diff / (2.0 * col_str * col_str + 0.001));

            let w = spatial * range * col_range;
            sum += sample_c * w;
            weight_sum += w;
        }
    }

    let filtered = select(center, sum / weight_sum, weight_sum > 0.0);
    let result = center * detail + filtered * (1.0 - detail);

    textureStore(output_tex, coords, vec4<f32>(clamp(result, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
}
