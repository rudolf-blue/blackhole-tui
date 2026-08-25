struct P {
    res      : vec2<u32>,
    exposure : f32,
    _p       : vec2<u32>,
};

@group(0) @binding(0) var<uniform> pu : P;
@group(0) @binding(1) var<storage, read> field : array<vec4<f32>>;
@group(0) @binding(2) var out_tex : texture_storage_2d<rgba8unorm, write>;

const N_STOPS : u32 = {COLORMAP_N}u;
{COLORMAP_DATA}

fn ramp(t: f32) -> vec3<f32> {
    let tt = clamp(t, 0.0, 1.0);
    var i: u32 = 0u;
    loop {
        if (i + 1u >= N_STOPS) { break; }
        if (tt <= STOPS[i + 1u].x) { break; }
        i += 1u;
    }
    let a = STOPS[i];
    let b = STOPS[min(i + 1u, N_STOPS - 1u)];
    let f = clamp((tt - a.x) / max(b.x - a.x, 1e-9), 0.0, 1.0);
    return mix(a.yzw, b.yzw, vec3<f32>(f));
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= pu.res.x || gid.y >= pu.res.y) { return; }
    let lin = max(field[gid.y * pu.res.x + gid.x].r, 0.0);
    let t = 1.0 - exp(-lin * pu.exposure);
    let c = ramp(t);
    textureStore(out_tex, gid.xy, vec4<f32>(c, 1.0));
}
