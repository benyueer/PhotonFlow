struct LutParams {
    intensity: f32,  // 0-100
    _pad: vec3<f32>,
}

@group(0) @binding(0) var input_tex: texture_2d<f32>;
@group(0) @binding(1) var output_tex: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var lut_tex: texture_3d<f32>;
@group(0) @binding(3) var lut_sampler: sampler;
@group(0) @binding(4) var<uniform> params: LutParams;

@compute @workgroup_size(8, 8)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = textureDimensions(input_tex);
    if gid.x >= u32(size.x) || gid.y >= u32(size.y) { return; }

    let color = textureLoad(input_tex, vec2<i32>(gid.xy), 0).rgb;
    let lut_color = textureSampleLevel(lut_tex, lut_sampler, color, 0.0).rgb;
    let intensity = params.intensity / 100.0;
    let result = mix(color, lut_color, intensity);

    textureStore(output_tex, vec2<i32>(gid.xy), vec4<f32>(clamp(result, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
}
