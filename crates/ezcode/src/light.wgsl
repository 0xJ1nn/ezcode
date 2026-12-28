// What every light of the window is made of: where it stands, noise, and the ring that a message sends out.

fn origin() -> vec2<f32> { return u_rune.params[0].xy; }
fn pointer() -> vec2<f32> { return u_rune.params[0].zw; }
fn clock() -> f32 { return u_rune.params[1].x; }
fn energy() -> f32 { return u_rune.params[1].y; }
fn since() -> f32 { return u_rune.params[1].z; }
fn strength() -> f32 { return u_rune.params[1].w; }

fn h1(p: vec2<f32>) -> f32 {
    var a = fract(p.xyx * 0.1031);
    a += dot(a, a.yzx + 33.33);
    return fract((a.x + a.y) * a.z);
}

fn vn(p: vec2<f32>) -> f32 {
    let i = floor(p);
    var f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(h1(i), h1(i + vec2(1.0, 0.0)), f.x),
        mix(h1(i + vec2(0.0, 1.0)), h1(i + vec2(1.0, 1.0)), f.x),
        f.y,
    );
}

fn ring(r: f32) -> f32 {
    let p = since();
    if (p >= 1.5) { return 0.0; }
    let d = (r - p * 1000.0) / 64.0;
    return exp(-d * d) * (1.0 - p / 1.5);
}
