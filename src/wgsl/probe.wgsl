struct P {
    n         : u32,
    mode      : u32,
    max_steps : u32,
    _p        : u32,
    b_lo      : f32,
    b_hi      : f32,
    r_start   : f32,
    _p2       : f32,
};

@group(0) @binding(0) var<uniform> p : P;
@group(0) @binding(1) var<storage, read_write> lanes : array<vec4<f32>>;

const CURVE  : f32 = 3.0;
const STEP_H : f32 = 0.35;
const STEP_C : f32 = 200.0;
const STEP_MAX : f32 = 0.25;

fn integrate(b: f32) -> vec4<f32> {
    let u_start = 1.0 / p.r_start;
    var uu = u_start;
    var vv = sqrt(max(1.0 / (b * b) - uu * uu + 2.0 * uu * uu * uu, 1e-12));
    let k0 = 1.0 / (b * b);
    var phi = 0.0;
    var drift = 0.0;
    var umax = uu;
    var turned = false;
    var i: u32 = 0u;
    loop {
        if (uu >= 0.5) {
            return vec4<f32>(0.0, phi, umax, drift);
        }
        var h = STEP_H / (1.0 + STEP_C * uu * uu);
        h = min(h, STEP_MAX);
        let uprev = uu;
        let phiprev = phi;
        let a1 = vv;
        let q1 = CURVE * uu * uu - uu;
        let u2 = uu + 0.5 * h * a1; let v2 = vv + 0.5 * h * q1;
        let a2 = v2;
        let q2 = CURVE * u2 * u2 - u2;
        let u3 = uu + 0.5 * h * a2; let v3 = vv + 0.5 * h * q2;
        let a3 = v3;
        let q3 = CURVE * u3 * u3 - u3;
        let u4 = uu + h * a3;       let v4 = vv + h * q3;
        let a4 = v4;
        let q4 = CURVE * u4 * u4 - u4;
        let unew = uu + (h / 6.0) * (a1 + 2.0 * a2 + 2.0 * a3 + a4);
        let vnew = vv + (h / 6.0) * (q1 + 2.0 * q2 + 2.0 * q3 + q4);
        uu = unew;
        vv = vnew;
        phi = phi + h;

        let k = vv * vv + uu * uu - 2.0 * uu * uu * uu;
        drift = max(drift, abs(k - k0) / k0);
        umax = max(umax, uu);
        if (vv < 0.0) { turned = true; }
        if (turned && uu <= u_start) {
            // interpolate the crossing of u_start within the step
            let t = clamp((uprev - u_start) / max(uprev - uu, 1e-12), 0.0, 1.0);
            let phi_end = phiprev + t * h;
            return vec4<f32>(1.0, phi_end, umax, drift);
        }
        i += 1u;
        if (i >= p.max_steps) {
            return vec4<f32>(2.0, phi, umax, drift);
        }
    }
    return vec4<f32>(2.0, phi, umax, drift);
}

@compute @workgroup_size(64, 1, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (i >= p.n) { return; }
    if (p.mode == 1u) {
        var lo = p.b_lo + f32(i) * 1e-7;
        var hi = p.b_hi + f32(i) * 1e-7;
        for (var k: u32 = 0u; k < 28u; k++) {
            let mid = 0.5 * (lo + hi);
            let st = integrate(mid).x;
            if (st < 0.5) {
                lo = mid;
            } else if (st < 1.5) {
                hi = mid;
            } else {
                break;
            }
        }
        lanes[i] = vec4<f32>(0.5 * (lo + hi), lo, hi, 0.0);
    } else {
        lanes[i] = integrate(lanes[i].x);
    }
}
