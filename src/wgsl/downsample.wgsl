struct D {
    src : vec2<u32>,
    dst : vec2<u32>,
    _p  : vec2<u32>,
};

@group(0) @binding(0) var<uniform> dpar : D;
@group(0) @binding(1) var<storage, read> src : array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> dst : array<vec4<f32>>;

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= dpar.dst.x || gid.y >= dpar.dst.y) { return; }
    let x0 = gid.x * dpar.src.x / dpar.dst.x;
    let x1 = max((gid.x + 1u) * dpar.src.x / dpar.dst.x, x0 + 1u);
    let y0 = gid.y * dpar.src.y / dpar.dst.y;
    let y1 = max((gid.y + 1u) * dpar.src.y / dpar.dst.y, y0 + 1u);
    var acc = vec3<f32>(0.0);
    var cnt = 0.0;
    for (var y = y0; y < y1; y++) {
        for (var x = x0; x < x1; x++) {
            acc += src[y * dpar.src.x + x].rgb;
            cnt += 1.0;
        }
    }
    dst[gid.y * dpar.dst.x + gid.x] = vec4<f32>(acc / vec3<f32>(cnt), 0.0);
}
