// 2D complex-plane accumulation entry point.
@compute @workgroup_size(8, 8, 1)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = vec2<u32>(u.resolution.xy);
    if (gid.x >= dims.x || gid.y >= dims.y) {
        return;
    }
    let sample_i = u32(u.render0.x);
    let jx = halton(sample_i + 1u, 2u) - 0.5;
    let jy = halton(sample_i + 1u, 3u) - 0.5;
    let local = vec2<i32>(gid.xy);
    let full = u.tile_offset.xy + vec2<f32>(gid.xy) + vec2<f32>(0.5 + jx, 0.5 + jy);
    let uv = full / max(u.target_resolution.xy, vec2<f32>(1.0));
    var val = render2d(uv);
    if (!(val.x >= 0.0 && val.y >= 0.0 && val.z >= 0.0) || any(val.rgb > vec3<f32>(1.0e6))) {
        val = vec4<f32>(0.02, 0.025, 0.04, 8.0);
    }
    val = vec4<f32>(clamp(val.rgb, vec3<f32>(0.0), vec3<f32>(160.0)), clamp(val.a, 0.01, 80.0));
    if (sample_i > 0u) {
        let prev = textureLoad(prev_tex, local, 0);
        let w = 1.0 / f32(sample_i + 1u);
        val = mix(prev, val, w);
    }
    textureStore(curr_tex, local, val);
}
