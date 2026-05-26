// histogram.wgsl -- Single-pass 256-bin per-channel histogram with global atomics.
// Reads from an input texture and accumulates R, G, B bin counts into
// three separate storage regions of one contiguous buffer.

@group(0) @binding(0) var input_tex: texture_2d<f32>;
@group(0) @binding(1) var<storage, read_write> hist_r: array<atomic<u32>, 256>;
@group(0) @binding(2) var<storage, read_write> hist_g: array<atomic<u32>, 256>;
@group(0) @binding(3) var<storage, read_write> hist_b: array<atomic<u32>, 256>;

@compute @workgroup_size(8, 8)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = textureDimensions(input_tex);
    if gid.x >= u32(size.x) || gid.y >= u32(size.y) { return; }

    let color = textureLoad(input_tex, vec2<i32>(gid.xy), 0).rgb;

    // Quantize to 256 bins. Input values are expected in [0, 1] after tone mapping.
    let r_bin = u32(clamp(color.r * 255.0, 0.0, 255.0));
    let g_bin = u32(clamp(color.g * 255.0, 0.0, 255.0));
    let b_bin = u32(clamp(color.b * 255.0, 0.0, 255.0));

    atomicAdd(&hist_r[r_bin], 1u);
    atomicAdd(&hist_g[g_bin], 1u);
    atomicAdd(&hist_b[b_bin], 1u);
}
