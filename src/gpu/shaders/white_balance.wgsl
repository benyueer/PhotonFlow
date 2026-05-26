fn srgb_to_linear(srgb: vec3<f32>) -> vec3<f32> {
    return select(
        pow((srgb + vec3<f32>(0.055)) / vec3<f32>(1.055), vec3<f32>(2.4)),
        srgb / vec3<f32>(12.92),
        srgb <= vec3<f32>(0.04045)
    );
}

struct WBParams {
    temperature: f32,  // -100 to 100
    tint: f32,         // -100 to 100
    _pad: vec2<f32>,
}

@group(0) @binding(0) var input_tex: texture_2d<f32>;
@group(0) @binding(1) var output_tex: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var<uniform> params: WBParams;

@compute @workgroup_size(8, 8)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = textureDimensions(input_tex);
    if gid.x >= size.x || gid.y >= size.y { return; }

    let coords = vec2<i32>(i32(gid.x), i32(gid.y));
    let srgba = textureLoad(input_tex, coords, 0);
    // Decode sRGB to linear — source texture is Rgba8UnormSrgb, textureLoad returns raw sRGB
    var color = srgb_to_linear(srgba.rgb);

    let temp = params.temperature / 100.0;
    let tint = params.tint / 100.0;

    color.r += temp * 0.1;
    color.b -= temp * 0.1;
    color.g += tint * 0.05;

    textureStore(output_tex, coords, vec4<f32>(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), srgba.a));
}
