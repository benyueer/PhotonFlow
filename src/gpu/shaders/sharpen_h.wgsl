struct SharpenParams {
    amount: f32,    // 0-150
    radius: f32,    // 0.1-3.0
    detail: f32,    // 0-100
    _pad: f32,
}

@group(0) @binding(0)
var input_tex: texture_2d<f32>;

@group(0) @binding(1)
var output_tex: texture_storage_2d<rgba16float, write>;

@group(0) @binding(2)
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

    for (var dx = -r; dx <= r; dx++) {
        let sx = clamp(i32(gid.x) + dx, 0, i32(size.x) - 1);
        let w = exp(-f32(dx * dx) / sigma2);
        sum += textureLoad(input_tex, vec2<i32>(sx, i32(gid.y)), 0).rgb * w;
        weight_sum += w;
    }

    textureStore(output_tex, vec2<i32>(i32(gid.x), i32(gid.y)), vec4<f32>(sum / weight_sum, 1.0));
}
