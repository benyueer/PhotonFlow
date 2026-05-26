struct GrainParams {
    amount: f32,      // 0-100
    size: f32,        // 0-100
    roughness: f32,   // 0-100
    _pad: f32,
}

@group(0) @binding(0)
var input_tex: texture_2d<f32>;

@group(0) @binding(1)
var output_tex: texture_storage_2d<rgba16float, write>;

@group(0) @binding(2)
var<uniform> params: GrainParams;

fn hash(x: u32, y: u32) -> f32 {
    var h = x * 374761393u + y * 668265263u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    h = h ^ (h >> 16u);
    return f32(h) / f32(0xFFFFFFFFu);
}

@compute @workgroup_size(8, 8)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = textureDimensions(input_tex);
    if (gid.x >= size.x || gid.y >= size.y) {
        return;
    }

    let coords = vec2<i32>(i32(gid.x), i32(gid.y));
    let color = textureLoad(input_tex, coords, 0).rgb;

    let grain_scale = 1.0 + params.size / 25.0;
    let amount = params.amount / 100.0 * 0.3;
    let roughness = params.roughness / 100.0;

    let nx = u32(f32(gid.x) / grain_scale);
    let ny = u32(f32(gid.y) / grain_scale);
    let coarse = hash(nx, ny);
    let fine = hash(gid.x, gid.y);
    let noise = coarse * (1.0 - roughness) + fine * roughness;
    let grain = (noise - 0.5) * amount;

    textureStore(output_tex, coords, vec4<f32>(clamp(color + vec3<f32>(grain), vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
}
