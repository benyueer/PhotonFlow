fn srgb_to_linear(srgb: vec3<f32>) -> vec3<f32> {
    return select(
        pow((srgb + vec3<f32>(0.055)) / vec3<f32>(1.055), vec3<f32>(2.4)),
        srgb / vec3<f32>(12.92),
        srgb <= vec3<f32>(0.04045)
    );
}

fn linear_to_srgb(lin: vec3<f32>) -> vec3<f32> {
    return select(
        vec3<f32>(1.055) * pow(lin, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055),
        lin * vec3<f32>(12.92),
        lin <= vec3<f32>(0.0031308)
    );
}

fn luminance(color: vec3<f32>) -> f32 {
    return dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn smoothstep_val(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}
