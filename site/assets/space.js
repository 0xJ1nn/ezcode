// Runs the space scene: it flies from stop to stop as the page scrolls and changes material in a wave.
import { HUES, LENS, QUAD, SCENE } from "./space-glsl.js";

export const MATERIALS = ["ascii", "halftone", "particles", "led", "liquid"];
const RAMP = " .:-~=+*co%&8#@";
const NOWHERE = [0, 0, -4, 0];
const linear = (hex) => [1, 3, 5].map((i) => (parseInt(hex.slice(i, i + 2), 16) / 255) ** 2.2);
const PLUMES = ["blue", "coral", "mint", "amber"].flatMap((hue, i) => [...linear(HUES[hue]), i ? 0.8 : 0.62]);
const mix = (a, b, k) => a + (b - a) * k;
const START = { planet: [0, 0, 9, 1], ships: [], nose: [0.8, 0.5, 0.1], warp: 0, cool: 0, dim: 1, shade: 0.45 };

function program(gl, fragment) {
	const made = gl.createProgram();
	for (const [type, source] of [[gl.VERTEX_SHADER, QUAD], [gl.FRAGMENT_SHADER, fragment]]) {
		const shader = gl.createShader(type);
		gl.shaderSource(shader, source);
		gl.compileShader(shader);
		gl.attachShader(made, shader);
	}
	gl.linkProgram(made);
	if (!gl.getProgramParameter(made, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(made));
	const places = new Map();
	const at = (name) => {
		if (!places.has(name)) places.set(name, gl.getUniformLocation(made, name));
		return places.get(name);
	};
	return { use: () => gl.useProgram(made), at };
}

/** The letters of the ASCII material, from light to heavy, in the terminal's typeface. */
function drawLetters(gl, texture) {
	const sheet = Object.assign(document.createElement("canvas"), { width: RAMP.length * 28, height: 48 });
	const pen = sheet.getContext("2d");
	Object.assign(pen, { fillStyle: "#fff", font: "600 42px 'Geist Mono', monospace", textAlign: "center", textBaseline: "middle" });
	[...RAMP].forEach((letter, i) => pen.fillText(letter, i * 28 + 14, 26));
	gl.activeTexture(gl.TEXTURE1);
	gl.bindTexture(gl.TEXTURE_2D, texture);
	gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, sheet);
	gl.generateMipmap(gl.TEXTURE_2D);
}

/**
 * Draws on `canvas`. `stops(aspect)` lists where everything is at each stop: planet and ships are [x, y, z, size].
 * Returns null where WebGL 2 is missing.
 */
export function createSpace(canvas, stops, { material = "liquid", still = false, start = 0 } = {}) {
	const touch = matchMedia("(pointer: coarse)").matches;
	const gl = canvas.getContext("webgl2", { alpha: false, antialias: false, powerPreference: "high-performance" });
	if (!gl) return null;
	const [scene, lens] = [program(gl, SCENE), program(gl, LENS)];
	gl.bindVertexArray(gl.createVertexArray());
	const [sky, metal, letters, frame] = [gl.createTexture(), gl.createTexture(), gl.createTexture(), gl.createFramebuffer()];
	drawLetters(gl, letters);

	const scale = Math.min(devicePixelRatio, 1.5);
	let [w, h, list] = [0, 0, []];
	// The share of the scene's buffers that is drawn into: the most this machine can keep up with, and the share now.
	let [most, detail] = [1, 1];
	let [from, to] = [MATERIALS.indexOf(material), MATERIALS.indexOf(material)];
	let [waveAt, centre] = [-1e6, [0, 0]];
	let [target, place, clock, last, queued] = [start, start, 60, 0, 0];
	let [ticked, scrolled, covered] = [0, -1e6, false];
	let [slow, counted] = [0, 0];
	let [first, lowered, raised, good, capped] = [0, 0, 0, 0, false];
	const [mouse, aim] = [[0, 0], [0, 0]];

	const resize = () => {
		if (w === canvas.clientWidth && h === canvas.clientHeight) return;
		[w, h] = [canvas.clientWidth, canvas.clientHeight];
		if (!w || !h) return;
		const dpr = Math.min(devicePixelRatio, 2);
		Object.assign(canvas, { width: Math.round(w * dpr), height: Math.round(h * dpr) });
		list = stops(w / h).map((stop) => ({ ...START, ...stop }));
		gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
		[[sky, gl.TEXTURE0], [metal, gl.TEXTURE2]].forEach(([texture, unit], i) => {
			gl.activeTexture(unit);
			gl.bindTexture(gl.TEXTURE_2D, texture);
			gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, Math.round(w * scale), Math.round(h * scale), 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
			for (const side of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, side, gl.LINEAR);
			for (const side of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, side, gl.CLAMP_TO_EDGE);
			gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0 + i, gl.TEXTURE_2D, texture, 0);
		});
		gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
	};

	/** Finds the most detail this machine can keep up with. */
	const pace = (step) => {
		if (step > 200) return;
		slow += step;
		counted += 1;
		if (counted < 45) return;
		const mean = slow / counted;
		[slow, counted] = [0, 0];
		if (capped) return;
		if (mean > 21) {
			if (!lowered) first = mean;
			// Two steps down and no faster: something else sets the rate, such as a phone's low power mode.
			capped = lowered === 2 && !raised && mean > first * 0.9;
			most = capped ? 0.75 : Math.max(0.5 / scale, most * 0.75);
			lowered += 1;
			good = 0;
		} else if (mean < 18 && most < 1 && !(raised && lowered > raised)) {
			good += 1;
			if (good < 3) return;
			most = Math.min(1, most / 0.75);
			raised = lowered;
			good = 0;
		}
	};

	const draw = (now) => {
		queued = 0;
		if (!w || !h) return;
		if (!still) pace(now - ticked);
		ticked = now;
		// A phone draws 60 times a second at most, and 30 while a panel covers the sky.
		if (touch && !still && now - last < (covered ? 30 : 12)) return ask();
		const step = Math.min(now - last, 100);
		last = now;
		if (!still) clock += step / 1000;
		const ease = (rate) => 1 - (1 - rate) ** (step / 16.7);
		mouse.forEach((m, i) => { mouse[i] += (aim[i] - m) * ease(0.045); });
		place = still ? target : place + (target - place) * ease(0.08);
		// It also draws with less detail behind a panel or while the page moves, and sharpens when it rests.
		const share = touch && !still ? (covered ? 0.5 : now - scrolled < 160 ? 0.7 : 1) : 1;
		detail = still ? most : detail + (most * share - detail) * ease(0.2);
		const [across, down] = [Math.round(w * scale), Math.round(h * scale)];
		const [cols, rows] = [Math.round(across * detail), Math.round(down * detail)];
		const index = Math.min(Math.floor(place), list.length - 1);
		const [one, two] = [list[index], list[Math.min(index + 1, list.length - 1)]];
		const part = place - index;
		const k = part * part * (3 - 2 * part);
		const both = (a, b) => a.map((v, i) => mix(v, b[i], k));
		const ship = (stop, i) => stop.ships[i] ?? NOWHERE;

		gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
		gl.viewport(0, 0, cols, rows);
		scene.use();
		gl.uniform1f(scene.at("t"), clock);
		gl.uniform2f(scene.at("size"), cols, rows);
		gl.uniform2f(scene.at("mouse"), ...mouse);
		gl.uniform4fv(scene.at("planet"), both(one.planet, two.planet));
		gl.uniform4fv(scene.at("craft"), [0, 1, 2, 3].flatMap((i) => {
			const [a, b] = [ship(one, i), ship(two, i)];
			// A ship that joins or leaves grows or shrinks on the spot.
			return both(a[3] ? a : [...b.slice(0, 3), 0], b[3] ? b : [...a.slice(0, 3), 0]);
		}));
		gl.uniform4fv(scene.at("plume"), PLUMES);
		gl.uniform3fv(scene.at("nose"), both(one.nose, two.nose));
		for (const name of ["warp", "cool"]) gl.uniform1f(scene.at(name), mix(one[name], two[name], k));
		gl.drawArrays(gl.TRIANGLES, 0, 3);

		gl.bindFramebuffer(gl.FRAMEBUFFER, null);
		gl.viewport(0, 0, canvas.width, canvas.height);
		lens.use();
		["scene", "glyphs", "metal"].forEach((name, unit) => gl.uniform1i(lens.at(name), unit));
		gl.uniform2f(lens.at("size"), w, h);
		gl.uniform2f(lens.at("centre"), ...centre);
		gl.uniform2f(lens.at("fill"), cols / across, rows / down);
		gl.uniform2f(lens.at("rim"), (cols - 0.5) / across, (rows - 0.5) / down);
		gl.uniform1f(lens.at("dpr"), canvas.width / w);
		gl.uniform1f(lens.at("t"), clock);
		gl.uniform1f(lens.at("count"), RAMP.length);
		for (const name of ["dim", "shade"]) gl.uniform1f(lens.at(name), mix(one[name], two[name], k));
		const wave = still ? 1e5 : (Math.max(0, now - waveAt) / 1000) ** 1.5 * 900;
		if (wave > Math.hypot(w, h) + 200) from = to;
		gl.uniform1f(lens.at("wave"), wave);
		gl.uniform1i(lens.at("from"), from);
		gl.uniform1i(lens.at("to"), to);
		gl.drawArrays(gl.TRIANGLES, 0, 3);
		if (!still) ask();
	};
	const ask = () => { queued ||= requestAnimationFrame(draw); };

	new ResizeObserver(() => { resize(); ask(); }).observe(canvas);
	addEventListener("pointermove", (event) => {
		aim[0] = event.clientX / innerWidth * 2 - 1;
		aim[1] = 1 - event.clientY / innerHeight * 2;
	}, { passive: true });
	document.fonts.load("600 42px 'Geist Mono'").then(() => { drawLetters(gl, letters); ask(); });
	resize();
	ask();

	return {
		/** Flies to `stop`. `behind` says that a panel covers the sky. */
		go(stop, behind = false) {
			[target, covered, scrolled] = [stop, behind, performance.now()];
			ask();
		},
		material(name, x = w * 0.7, y = h * 0.4) {
			const next = MATERIALS.indexOf(name);
			if (next < 0 || next === to) return;
			[from, to, waveAt, centre] = [to, next, performance.now(), [x, h - y]];
			ask();
		},
		move(on) { still = !on; last = performance.now(); ask(); },
	};
}
