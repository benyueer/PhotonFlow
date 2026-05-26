struct ToneMapParams {
    method: u32,  // 0=ACES, 1=Reinhard, 2=Linear
    _pad: vec3<u32>,
}

@group(0) @binding(0) var input_tex: texture_2d<f32>;
@group(0) @binding(1) var output_tex: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var<uniform> params: ToneMapParams;

fn linear_to_srgb(lin: vec3<f32>) -> vec3<f32> {
    return select(
        vec3<f32>(1.055) * pow(lin, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055),
        lin * vec3<f32>(12.92),
        lin <= vec3<f32>(0.0031308)
    );
}

fn aces(x: f32) -> f32 {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), 0.0, 1.0);
}

fn reinhard(x: f32) -> f32 {
    return x / (1.0 + x);
}

@compute @workgroup_size(8, 8)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = textureDimensions(input_tex);
    if gid.x >= u32(size.x) || gid.y >= u32(size.y) { return; }

    var color = textureLoad(input_tex, vec2<i32>(gid.xy), 0).rgb;

    if params.method == 0u {
        color = vec3<f32>(aces(color.r), aces(color.g), aces(color.b));
    } else if params.method == 1u {
        color = vec3<f32>(reinhard(color.r), reinhard(color.g), reinhard(color.b));
    }

    // Encode to sRGB for display — the render pass samples this texture directly
    color = linear_to_srgb(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)));
    textureStore(output_tex, vec2<i32>(gid.xy), vec4<f32>(color, 1.0));
}
