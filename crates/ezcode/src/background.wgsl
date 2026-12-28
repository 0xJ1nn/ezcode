// The light behind the conversation: a curve that moves behind glass, faint enough to read over, frosted where there is
// text and under the prompt box. The light is a formula, so frosting it needs no blur and no second pass.
// TEXTURE is set by the caller: 1 dots, 2 dither, 3 grain, 4 smoke, 5 glass, 6 pixels, 7 lines.

// The sheet the light is made for. A small picture shows it from further away.
fn area() -> vec2<f32> { return u_rune.size / u_rune.params[4].w; }

fn fbm(at: vec2<f32>) -> f32 {
    var p = at;
    var a = 0.5;
    var s = 0.0;
    for (var i = 0; i < 4; i++) {
        s += a * vn(p);
        p = p * 2.03 + 7.1;
        a *= 0.5;
    }
    return s;
}

fn b2(at: vec2<f32>) -> f32 {
    let a = floor(at);
    return fract(a.x / 2.0 + a.y * a.y * 0.75);
}

fn b8(a: vec2<f32>) -> f32 { return (b2(0.25 * a) * 0.25 + b2(0.5 * a)) * 0.25 + b2(a); }

fn ramp(i: f32) -> vec3<f32> {
    let c0 = u_rune.params[5].rgb;
    let c1 = u_rune.params[6].rgb;
    let c2 = u_rune.params[7].rgb;
    return select(mix(c1, c2, i * 2.0 - 1.0), mix(c0, c1, i * 2.0), i < 0.5);
}

fn band(q: vec2<f32>) -> f32 {
    let size = area();
    let t = clock();
    let e = energy();
    let u = q / size + pointer() * 0.014;
    let s = min(1.0, size.x / 900.0);
    let y = 0.86 - 0.40 * s * pow(clamp(u.x, 0.0, 1.0), 1.6)
        + (0.035 + 0.05 * e) * sin(q.x / 190.0 + pointer().x * 0.2 + t)
        + (0.02 + 0.03 * e) * sin(q.x / 84.0 - t * 1.7);
    let d = y - u.y;
    let above = 1.0 - smoothstep(0.0, 0.13 + 0.06 * e, d);
    let below = pow(1.0 - smoothstep(0.0, 0.6, -d), 1.4);
    return clamp(select(below, above, d > 0.0) + 0.7 * ring(length(q - origin())), 0.0, 1.0);
}

fn away(q: vec2<f32>, b: vec4<f32>) -> f32 {
    return smoothstep(0.0, 110.0, length(max(max(b.xy - q, q - b.zw), vec2(0.0))));
}

fn calm(q: vec2<f32>) -> f32 { return away(q, u_rune.params[2]) * smoothstep(24.0, 150.0, q.y); }

fn dim(q: vec2<f32>) -> f32 { return mix(0.35, 1.0, calm(q)); }

fn texture_at(z: vec2<f32>, px: f32) -> vec3<f32> {
    let c0 = u_rune.params[5].rgb;
    let t = clock();
    if (TEXTURE == 1) {
        let c = (floor(z / 8.0) + 0.5) * 8.0;
        let i = band(c) * dim(c);
        let r = 3.7 * sqrt(i);
        return mix(c0, ramp(0.3 + 0.7 * i), (1.0 - smoothstep(r - px, r + px, length(z - c))) * step(0.02, i));
    }
    if (TEXTURE == 2) {
        let g = floor(z / 3.0);
        let c = (g + 0.5) * 3.0;
        let v = band(c) * dim(c) * 1.9;
        let k = floor(v) + step(b8(g) + 0.01, fract(v));
        return select(select(u_rune.params[7].rgb, u_rune.params[6].rgb, k < 1.5), c0, k < 0.5);
    }
    if (TEXTURE == 3) {
        let i = band(z) * dim(z);
        let n = h1(floor(z * 1.5));
        return ramp(clamp(i + (n - 0.5) * 0.75 * smoothstep(0.0, 0.18, i), 0.0, 1.0));
    }
    if (TEXTURE == 4) {
        let p = z / 330.0;
        let w = vec2(fbm(p + vec2(t * 0.12, 0.0)), fbm(p + vec2(5.2, 1.3 - t * 0.14)));
        let f = fbm(p * 1.2 + 2.6 * w);
        let i = band(z + (w - 0.5) * vec2(420.0, 300.0)) * smoothstep(0.18, 0.62, f) * 1.15 * dim(z);
        return ramp(clamp(i, 0.0, 1.0));
    }
    if (TEXTURE == 5) {
        let w = 36.0;
        let f = fract(z.x / w);
        let k = floor(z.x / w);
        let i = band(vec2((k + 0.5) * w + (f - 0.5) * w * 2.4, z.y - (f - 0.5) * 96.0)) * dim(z);
        return mix(ramp(i), c0, 0.42 * pow(f, 4.0) * step(0.02, i));
    }
    if (TEXTURE == 6) {
        let g = floor(z / 18.0);
        let c = (g + 0.5) * 18.0;
        let b = band(c) * dim(c);
        return ramp(clamp(floor((b + (h1(g) - 0.5) * 0.3 * smoothstep(0.0, 0.15, b)) * 8.0 + 0.5) / 8.0, 0.0, 1.0));
    }
    let i = band(z) * dim(z);
    let l = (z.y + 34.0 * sin(z.x / 150.0 + t * 0.8) + 12.0 * sin(z.x / 47.0 - t)) / 8.0;
    let w = 0.46 * i;
    return mix(c0, ramp(0.3 + 0.7 * i), (1.0 - smoothstep(w - 0.09, w + 0.09, abs(fract(l) - 0.5))) * step(0.03, i));
}

// A small picture is a large one made smaller: each of its points is several of the large one.
fn small(at: vec2<f32>, step: vec2<f32>) -> vec3<f32> {
    var sum = vec3(0.0);
    for (var i = 0; i < 9; i++) {
        let part = vec2(f32(i % 3), f32(i / 3)) - 1.0;
        let z = at + part * step / 3.0;
        let far = mix(mix(u_rune.params[5].rgb, ramp(band(z) * 0.7), 0.13), texture_at(z, u_rune.params[4].y),
            smoothstep(0.05, 0.7, calm(z)));
        sum += far;
    }
    return mix(u_rune.params[5].rgb, sum / 9.0, strength());
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let c0 = u_rune.params[5].rgb;
    let step = fwidth(in.uv) * area();
    if (u_rune.params[4].w < 1.0) { return rune_from_srgb(vec4(small(in.uv * area(), step), 1.0)); }
    let b2 = u_rune.params[3];
    let round = u_rune.params[4].x;
    let px = u_rune.params[4].y;
    let square = u_rune.params[4].z;
    var z = in.uv * u_rune.size;
    if (square > 0.0) { z = (floor(z / square) + 0.5) * square; }
    var o = texture_at(z, px);
    let k = calm(z);
    if (k < 0.7) { o = mix(mix(c0, ramp(band(z) * 0.7), 0.13), o, smoothstep(0.05, 0.7, k)); }
    let p = abs(z - (b2.xy + b2.zw) * 0.5) - (b2.zw - b2.xy) * 0.5 + round;
    let edge = min(max(p.x, p.y), 0.0) + length(max(p, vec2(0.0))) - round;
    o = mix(mix(c0, ramp(band(z)), 0.5), o, smoothstep(-px, px, edge));
    return rune_from_srgb(vec4(mix(c0, o, strength()), 1.0));
}
