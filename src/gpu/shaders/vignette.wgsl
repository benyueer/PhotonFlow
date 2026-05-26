struct VignetteParams {
    amount: f32,      // -100 to 100
    midpoint: f32,    // 0-100
    roundness: f32,   // -100 to 100
    feather: f32,     // 0-100
}

@group(0) @binding(0)
var input_tex: texture_2d<f32>;

@group(0) @binding(1)
var output_tex: texture_storage_2d<rgba16float, write>;

@group(0) @binding(2)
var<uniform> params: VignetteParams;

fn smoothstep_v(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

@compute @workgroup_size(8, 8)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = textureDimensions(input_tex);
    if (gid.x >= size.x || gid.y >= size.y) {
        return;
    }

    let coords = vec2<i32>(i32(gid.x), i32(gid.y));
    let color = textureLoad(input_tex, coords, 0).rgb;

    let w = f32(size.x);
    let h = f32(size.y);
    let cx = w / 2.0;
    let cy = h / 2.0;

    let dx = (f32(gid.x) - cx) / cx;
    let dy = (f32(gid.y) - cy) / cy;
    let roundness = 1.0 + params.roundness / 100.0;
    let dist = sqrt(dx * dx + roundness * dy * dy);

    let mid = params.midpoint / 100.0;
    let feather = params.feather / 100.0;
    let vignette = 1.0 - (params.amount / 100.0) * smoothstep_v(mid, mid + feather, dist);

    textureStore(output_tex, coords, vec4<f32>(color * vignette, 1.0));
}
