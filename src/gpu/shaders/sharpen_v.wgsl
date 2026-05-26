struct SharpenParams {
    amount: f32,    // 0-150
    radius: f32,    // 0.1-3.0
    detail: f32,    // 0-100
    _pad: f32,
}

@group(0) @binding(0)
var input_tex: texture_2d<f32>;        // original image

@group(0) @binding(1)
var temp_tex: texture_2d<f32>;         // H-blurred intermediate

@group(0) @binding(2)
var output_tex: texture_storage_2d<rgba16float, write>;

@group(0) @binding(3)
var<uniform> params: SharpenParams;

@compute @workgroup_size(8, 8)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = textureDimensions(input_tex);
    if (gid.x >= size.x || gid.y >= size.y) {
        return;
    }

    let r = max(i32(ceil(params.radius)), 1);
    let sigma = max(params.radius, 0.5);
    let sigma2 = 2.0 * sigma * sigma;

    var sum = vec3<f32>(0.0);
    var weight_sum = 0.0;

    for (var dy = -r; dy <= r; dy++) {
        let sy = clamp(i32(gid.y) + dy, 0, i32(size.y) - 1);
        let w = exp(-f32(dy * dy) / sigma2);
        sum += textureLoad(temp_tex, vec2<i32>(i32(gid.x), sy), 0).rgb * w;
        weight_sum += w;
    }

    let blurred = sum / weight_sum;
    let original = textureLoad(input_tex, vec2<i32>(i32(gid.x), i32(gid.y)), 0).rgb;
    let detail_factor = 1.0 + params.detail / 100.0 * 2.0;
    let result = original + (original - blurred) * (params.amount / 100.0) * detail_factor;

    textureStore(output_tex, vec2<i32>(i32(gid.x), i32(gid.y)), vec4<f32>(clamp(result, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
}
