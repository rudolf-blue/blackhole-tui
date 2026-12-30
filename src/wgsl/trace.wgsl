struct U {
    res       : vec2<u32>,
    ss        : u32,
    flags     : u32,
    cam_pos   : vec4<f32>,
    right     : vec4<f32>,
    up        : vec4<f32>,
    fwd       : vec4<f32>,
    fov_tan   : f32,
    aspect    : f32,
    r_in      : f32,
    r_out     : f32,
    glow      : f32,
    noise_amp : f32,
    time      : f32,
    seed      : f32,
    esc_r     : f32,
    max_steps : f32,
    star_dens : f32,
    nebula    : f32,
};

@group(0) @binding(0) var<uniform> u : U;
@group(0) @binding(1) var<storage, read_write> field : array<vec4<f32>>;

const CURVE  : f32 = {CURVE};
const STEP_H : f32 = 0.35;
const STEP_C : f32 = 200.0;
const STEP_MAX : f32 = 0.25;

fn hash21(pIn: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(pIn.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}
fn hash31(pIn: vec3<f32>) -> f32 {
    var p3 = fract(pIn * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}
fn vnoise(pIn: vec2<f32>) -> f32 {
    let i = floor(pIn);
    let f = fract(pIn);
    let w = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, w.x), mix(c, d, w.x), w.y);
}

fn vnoise3(pIn: vec3<f32>) -> f32 {
    let i = floor(pIn);
    let f = fract(pIn);
    let w = f * f * (3.0 - 2.0 * f);
    let c000 = hash31(i);
    let c100 = hash31(i + vec3<f32>(1.0, 0.0, 0.0));
    let c010 = hash31(i + vec3<f32>(0.0, 1.0, 0.0));
    let c110 = hash31(i + vec3<f32>(1.0, 1.0, 0.0));
    let c001 = hash31(i + vec3<f32>(0.0, 0.0, 1.0));
    let c101 = hash31(i + vec3<f32>(1.0, 0.0, 1.0));
    let c011 = hash31(i + vec3<f32>(0.0, 1.0, 1.0));
    let c111 = hash31(i + vec3<f32>(1.0, 1.0, 1.0));
    let x00 = mix(c000, c100, w.x);
    let x10 = mix(c010, c110, w.x);
    let x01 = mix(c001, c101, w.x);
    let x11 = mix(c011, c111, w.x);
    return mix(mix(x00, x10, w.y), mix(x01, x11, w.y), w.z);
}

fn nebula_field(dir: vec3<f32>) -> f32 {
    let q = dir * 11.0 + vec3<f32>(u.seed * 1.7);
    var amp = 0.5;
    var frq = 1.0;
    var sum = 0.0;
    for (var o: u32 = 0u; o < 5u; o++) {
        sum += amp * vnoise3(q * frq);
        frq *= 2.07;
        amp *= 0.5;
    }
    let axis = normalize(vec3<f32>(0.31, 0.86, 0.40));
    let band = 0.35 + 0.65 * exp(-3.4 * dot(dir, axis) * dot(dir, axis));
    return sum * sum * band;
}

fn sky(dir: vec3<f32>) -> vec3<f32> {
    var col = vec3<f32>(u.glow);
    if ((u.flags & 8u) != 0u) {
        if (u.nebula > 0.0) {
            let nf = nebula_field(dir);
            let tint = mix(vec3<f32>(0.24, 0.28, 0.62), vec3<f32>(0.76, 0.42, 0.30),
                           clamp(nf * 1.6, 0.0, 1.0));
            col += tint * (u.nebula * nf);
        }
        let g  = dir * 43.0 + vec3<f32>(u.seed * 7.13);
        let id = floor(g);
        let f  = fract(g) - vec3<f32>(0.5);
        let h  = hash31(id);
        if (h < u.star_dens) {
            let off = vec3<f32>(
                hash31(id + vec3<f32>(11.0, 3.0, 7.0)),
                hash31(id + vec3<f32>(5.0, 23.0, 1.0)),
                hash31(id + vec3<f32>(91.0, 17.0, 53.0))) - vec3<f32>(0.5);
            let d  = length(f - off * 0.6);
            let hm = hash31(id + vec3<f32>(29.0, 61.0, 13.0));
            let b  = pow(hm, 14.0) * 9.0 * smoothstep(0.30, 0.02, d);
            let tint = mix(vec3<f32>(1.0, 0.74, 0.55), vec3<f32>(0.60, 0.76, 1.0), fract(h * 7.31));
            col += tint * b;
        }
    }
    return col;
}

fn phys_dir(tcoord: vec3<f32>, inv_r: f32, rh: vec3<f32>) -> vec3<f32> {
    let tr = dot(tcoord, rh);
    let tt = tcoord - vec3<f32>(tr) * rh;
    let a  = max(1.0 - 2.0 * inv_r, 1e-4);
    return normalize(tt + vec3<f32>(tr / sqrt(a)) * rh);
}

struct Hit {
    col : vec3<f32>,
    cls : f32,
}

fn shade_disk(rr: f32, pos: vec3<f32>, march_dir: vec3<f32>) -> Hit {
    var inten = pow(u.r_in / rr, 3.0);
    let ang = atan2(pos.y, pos.x);
    let nz  = vnoise3(vec3<f32>(cos(ang) * 2.5, sin(ang) * 2.5, rr * 1.9 + u.time * 0.4));
    inten = max(inten * (1.0 + u.noise_amp * (nz * 2.0 - 1.0)), 0.0);

    let rh     = pos / rr;
    let phihat = normalize(cross(vec3<f32>(0.0, 0.0, 1.0), rh));
    // no orbits inside 3
    let beta = min(sqrt(1.0 / max(rr - 2.0, 1e-4)), 0.99);
    let gam  = inverseSqrt(max(1.0 - beta * beta, 1e-5));
    // the photon flies opposite to the march
    let nphot = phys_dir(-march_dir, 1.0 / rr, rh);
    let mu   = dot(nphot, phihat);
    let rc   = length(u.cam_pos);
    let ggrav = sqrt(max(1.0 - 2.0 / rc, 1e-4) / max(1.0 - 2.0 / rr, 1e-4));
    var g = ggrav;
    if ((u.flags & 4u) != 0u) {
        g = ggrav / (gam * (1.0 - beta * mu));
    }
    // I_obs = g^4 * I_emit
    inten *= g * g * g * g;
    return Hit(vec3<f32>(inten), 2.0);
}

fn trace_ray(ro: vec3<f32>, rd: vec3<f32>) -> Hit {
    let r0 = length(ro);
    if (r0 < 2.02) { return Hit(vec3<f32>(0.0), 0.0); }
    let er = ro / r0;
    let cp = dot(rd, er);
    let sp2 = max(0.0, 1.0 - cp * cp);
    if (sp2 < 1e-10) { return Hit(vec3<f32>(0.0), 0.0); }
    let b2 = r0 * r0 * sp2 / max(1.0 - 2.0 / r0, 1e-4);

    let e1 = er;
    let e2 = normalize(rd - vec3<f32>(cp) * er);
    let u0 = 1.0 / r0;

    var uu  = u0;
    var vv  = sqrt(max(1.0 / b2 - u0 * u0 + 2.0 * u0 * u0 * u0, 1e-12));
    var phi = 0.0;

    var z_prev   = r0 * e1.z;
    var u_prev   = uu;
    var v_prev   = vv;
    var phi_prev = phi;
    var first    = true;

    let cap = min(u.max_steps, 8192.0);
    var i: u32 = 0u;
    loop {
        if (uu >= 0.5) { return Hit(vec3<f32>(0.0), 0.0); }
        let r   = 1.0 / uu;
        let cph = cos(phi);
        let sph = sin(phi);
        let zc  = r * (cph * e1.z + sph * e2.z);

        if (!first && (u.flags & 1u) != 0u && z_prev * zc < 0.0) {
            let t  = clamp(z_prev / (z_prev - zc), 0.0, 1.0);
            let um = mix(u_prev, uu, t);
            let rr = 1.0 / um;
            if (rr >= u.r_in && rr <= u.r_out) {
                let phim = mix(phi_prev, phi, t);
                let cm = cos(phim);
                let sm = sin(phim);
                let pos = rr * (cm * e1 + sm * e2);
                let dv  = mix(v_prev, vv, t);
                let rhm = cm * e1 + sm * e2;
                let thm = -sm * e1 + cm * e2;
                let march = (-(dv) / (um * um)) * rhm + rr * thm;
                let hv = shade_disk(rr, pos, march);
                return hv;
            }
        }

        var h = STEP_H / (1.0 + STEP_C * uu * uu);
        h = min(h, STEP_MAX);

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

        u_prev = uu; v_prev = vv; phi_prev = phi; z_prev = zc;
        uu = unew; vv = vnew;
        phi = phi + h;
        first = false;

        if (vv < 0.0 && 1.0 / max(uu, 1e-9) > u.esc_r) {
            let r_e  = 1.0 / uu;
            let rh_e = cos(phi) * e1 + sin(phi) * e2;
            let th_e = -sin(phi) * e1 + cos(phi) * e2;
            let march = (-(vv) / (uu * uu)) * rh_e + r_e * th_e;
            return Hit(sky(phys_dir(march, uu, rh_e)), 1.0);
        }
        i += 1u;
        if (f32(i) >= cap) {
            return Hit(vec3<f32>(0.0), 0.0);
        }
    }
    return Hit(vec3<f32>(0.0), 0.0);
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= u.res.x || gid.y >= u.res.y) { return; }
    let ss = max(u.ss, 1u);
    var acc  = vec3<f32>(0.0);
    var accc = 0.0;
    for (var sy: u32 = 0u; sy < ss; sy++) {
        for (var sx: u32 = 0u; sx < ss; sx++) {
            let jx = hash21(vec2<f32>(f32(gid.x * ss + sx), f32(gid.y * ss + sy))
                            + vec2<f32>(u.seed * 3.71, u.time * 17.0));
            let jy = hash21(vec2<f32>(jx * 91.7 + f32(sx * 7u), f32(gid.y) + u.time)
                            + vec2<f32>(u.seed * 5.19, 11.3));
            let ox = (f32(sx) + jx) / f32(ss);
            let oy = (f32(sy) + jy) / f32(ss);
            let px = ((f32(gid.x) + ox) / f32(u.res.x) * 2.0 - 1.0) * u.fov_tan * u.aspect;
            let py = (1.0 - (f32(gid.y) + oy) / f32(u.res.y) * 2.0) * u.fov_tan;
            let rd = normalize(u.fwd.xyz + u.right.xyz * vec3<f32>(px) + u.up.xyz * vec3<f32>(py));
            let hv = trace_ray(u.cam_pos.xyz, rd);
            acc  += max(hv.col, vec3<f32>(0.0));
            accc += hv.cls;
        }
    }
    let n = f32(ss * ss);
    field[gid.y * u.res.x + gid.x] = vec4<f32>(acc / vec3<f32>(n), accc / n);
}
