struct HPar {
    n     : u32,
    steps : u32,
    _p0   : u32,
    _p1   : u32,
    lam   : f32,
    h     : f32,
    _p2   : vec2<f32>,
};

@group(0) @binding(0) var<uniform> hp : HPar;
@group(0) @binding(1) var<storage, read_write> lanes : array<vec4<f32>>;

const CURVE : f32 = {CURVE};

fn deriv(s: array<f32, 5>) -> array<f32, 5> {
    let r    = s[0];
    let kr   = s[2];
    let kt   = s[3];
    let kphi = s[4];
    var d: array<f32, 5>;
    d[0] = kr;
    d[1] = kphi / (r * r);
    d[2] = kphi * kphi * (r - CURVE);
    d[3] = -2.0 * kt * kr / (r * r * (1.0 - 2.0 / r));
    d[4] = -2.0 * kr * kphi / r;
    return d;
}

@compute @workgroup_size(64, 1, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (i >= hp.n) { return; }
    let b = lanes[i].x;
    let e_const = 1.0;
    let l_const = b;

    let r0 = 50.0;
    let a0 = 1.0 - 2.0 / r0;
    var s: array<f32, 5>;
    s[0] = r0;
    s[1] = 0.0;
    s[2] = -sqrt(max(e_const * e_const - a0 * l_const * l_const / (r0 * r0), 1e-12));
    s[3] = e_const / a0;
    s[4] = l_const / (r0 * r0);

    var max_de = 0.0;
    var max_dl = 0.0;
    var max_null = 0.0;
    let h = hp.h;
    var t = 0.0;
    for (var k: u32 = 0u; k < hp.steps; k++) {
        let d1 = deriv(s);
        var s2: array<f32, 5>;
        var d2: array<f32, 5>;
        var s3: array<f32, 5>;
        var d3: array<f32, 5>;
        var s4: array<f32, 5>;
        for (var j = 0; j < 5; j++) {
            s2[j] = s[j] + 0.5 * h * d1[j];
        }
        d2 = deriv(s2);
        for (var j = 0; j < 5; j++) {
            s3[j] = s[j] + 0.5 * h * d2[j];
        }
        d3 = deriv(s3);
        for (var j = 0; j < 5; j++) {
            s4[j] = s[j] + h * d3[j];
        }
        let d4 = deriv(s4);
        for (var j = 0; j < 5; j++) {
            s[j] = s[j] + (h / 6.0) * (d1[j] + 2.0 * d2[j] + 2.0 * d3[j] + d4[j]);
        }
        t = t + h;

        let r    = s[0];
        let a    = 1.0 - 2.0 / r;
        let de   = abs(a * s[3] - e_const);
        let dl   = abs(r * r * s[4] - l_const);
        let nres = abs(-a * s[3] * s[3] + s[2] * s[2] / a + r * r * s[4] * s[4]);
        max_de   = max(max_de, de);
        max_dl   = max(max_dl, dl);
        max_null = max(max_null, nres);

        if (r < 2.05 || r > 200.0 || t >= hp.lam) { break; }
    }
    lanes[i] = vec4<f32>(max_de, max_dl, max_null, s[0]);
}
