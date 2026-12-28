// The picture of the effort: dots that rise higher and faster the harder the model thinks. On the highest level sparks fly.

fn glow(i: f32) -> vec3<f32> {
    let c0 = u_rune.params[2].rgb;
    let c1 = u_rune.params[3].rgb;
    let c2 = u_rune.params[4].rgb;
    let c3 = u_rune.params[5].rgb;
    if (i < 0.34) { return mix(c0, c1, i / 0.34); }
    if (i < 0.7) { return mix(c1, c2, (i - 0.34) / 0.36); }
    return mix(c2, c3, (i - 0.7) / 0.3);
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let size = u_rune.size;
    let t = clock();
    let e = energy();
    let c0 = u_rune.params[2].rgb;
    let c1 = u_rune.params[3].rgb;
    let q = in.uv * size;
    let g = floor(q / 6.0);
    let c = (g + 0.5) * 6.0;
    let x = c.x / size.x;
    let m = size.y * 0.5;
    let y = abs(c.y - m) / m;
    let s = 0.5 + 0.5 * sin(x * 11.0 - t * 3.0) * sin(x * 5.0 + t * 1.9);
    let n = vn(vec2(x * 16.0, t * 2.6));
    let sides = smoothstep(0.0, 0.12, x) * (1.0 - smoothstep(0.88, 1.0, x));
    let a = 0.04 + e * (0.35 * s + 0.75 * n) * sides;
    let hot = step(0.93, e);
    let k = ring(abs(c.x - origin().x) * 2.2);
    let sparks = hot * step(0.9, h1(g + floor(t * 5.0))) * step(y, a + 0.5);
    let on = step(y, a) + sparks + step(0.3, k);
    let i = clamp(1.0 - y / (a + 0.12) * 0.75 + k, 0.2, 1.0);
    let lit = select(mix(c0, c1, 0.3), glow(0.34 + 0.66 * i), on > 0.0);
    let px = 0.35;
    let o = mix(c0, lit, 1.0 - smoothstep(2.4 - px, 2.4 + px, length(q - c)));
    return rune_from_srgb(vec4(o, 1.0));
}
