// The object behind the page: one field of points that takes the brand's three materials in turn.
import { FULL_VS, LIGHT_FS, POINT_FS, POINT_VS } from "./scene-glsl.js";
import { packForms } from "./scene-shapes.js";

export const MATERIAL = { particles: 0, led: 1, halftone: 2, dust: 3 };
export const FORM = { cube: 0, crew: 1, device: 2, torus: 3, globe: 4 };

const PITCH = 0.42;
const SPIN = 0.22;
const MORPH_SECONDS = 1.7;

const program = (gl, vs, fs) => {
	const p = gl.createProgram();
	for (const [type, source] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) {
		const shader = gl.createShader(type);
		gl.shaderSource(shader, source);
		gl.compileShader(shader);
		gl.attachShader(p, shader);
	}
	gl.linkProgram(p);
	if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p) || "shader did not link");
	const at = {};
	for (let i = 0; i < gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i++) {
		const { name } = gl.getActiveUniform(p, i);
		at[name] = gl.getUniformLocation(p, name);
	}
	return { p, at };
};

const texture = (gl) => {
	const t = gl.createTexture();
	gl.bindTexture(gl.TEXTURE_2D, t);
	for (const side of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, side, gl.NEAREST);
	for (const side of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, side, gl.CLAMP_TO_EDGE);
	return t;
};

const color = (style, name) => {
	const hex = style.getPropertyValue(name).trim();
	return [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
};

/** Column-major rotation: yaw around the vertical axis, then pitch towards the viewer. */
const rotation = (yaw, pitch) => {
	const [c, s, C, S] = [Math.cos(yaw), Math.sin(yaw), Math.cos(pitch), Math.sin(pitch)];
	return [c, S * s, -C * s, 0, C, S, s, -S * c, C * c];
};

/**
 * Draws `stops` on `canvas`. A stop is `{ material, form, x, y, size, alpha, clear }`, or a function of the canvas
 * width and height that returns one. `clear` is where points start to thin out for text, and where they stop. Returns null when the browser cannot draw it; the page works without it.
 */
export const createScene = (canvas, stops, { still = false, paper = false, start = 0 } = {}) => {
	const gl = canvas.getContext("webgl2", { alpha: false, antialias: false, powerPreference: "low-power" });
	if (!gl) return null;
	let light;
	let point;
	try {
		light = program(gl, FULL_VS, LIGHT_FS);
		point = program(gl, POINT_VS, POINT_FS);
	} catch (error) {
		console.warn("scene:", error.message);
		return null;
	}
	gl.bindVertexArray(gl.createVertexArray());

	const small = canvas.clientWidth < 600;
	const cells = (canvas.clientWidth * canvas.clientHeight) / (small ? 36 : 64);
	const count = Math.round(Math.min(20000, cells));
	const packed = packForms(count);
	const surface = texture(gl);
	gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, packed.width, packed.height, 0, gl.RGBA, gl.FLOAT, packed.data);
	const lit = texture(gl);
	const buffer = gl.createFramebuffer();

	const style = getComputedStyle(canvas);
	const [ink, accent, dim, ground] = ["--ink", "--acc", "--dim", "--bg"].map((name) => color(style, name));
	const size = { w: 0, h: 0, ratio: 1, cell: 8, cols: 1, rows: 1 };
	const pose = { at: start, to: start, yaw: -0.6, tilt: [0, 0], aim: [0, 0], mouse: [9, 9], time: 0, force: null };
	let motion = !still;
	let visible = true;
	let queued = 0;
	let last = 0;

	const stop = (index) => {
		const pick = stops[Math.max(0, Math.min(stops.length - 1, index))];
		const { material, form = 0, x = 0, y = 0, size: scale = 1, alpha = 1, clear = [-9, -8] } = typeof pick === "function" ? pick(size.w / size.ratio, size.h / size.ratio) : pick;
		const shown = pose.force !== null && material !== MATERIAL.dust ? pose.force : material;
		return { shown: [shown, form], place: [x, y, scale, alpha], clear };
	};

	const drawLight = (a, b, mix, turn) => {
		const [first, second] = [a.shown[0] === MATERIAL.halftone, b.shown[0] === MATERIAL.halftone];
		if (!first && !second) return;
		const both = first && second;
		const from = first ? a : b;
		const place = both ? from.place.map((v, i) => v + (b.place[i] - v) * mix) : from.place;
		gl.disable(gl.BLEND);
		gl.useProgram(light.p);
		gl.bindFramebuffer(gl.FRAMEBUFFER, buffer);
		gl.viewport(0, 0, size.cols * 2, size.rows * 2);
		gl.uniform2f(light.at.uGrid, (size.w / size.cell) * 2, (size.h / size.cell) * 2);
		gl.uniform1f(light.at.uAspect, size.w / size.h);
		gl.uniformMatrix3fv(light.at.uR, false, turn);
		gl.uniform4fv(light.at.uAt, place);
		gl.uniform1i(light.at.uFormA, from.shown[1]);
		gl.uniform1i(light.at.uFormB, (both ? b : from).shown[1]);
		gl.uniform1f(light.at.uMix, both ? mix : 0);
		gl.drawArrays(gl.TRIANGLES, 0, 3);
	};

	const draw = () => {
		const index = Math.floor(pose.at);
		const mix = pose.at - index;
		const [a, b] = [stop(index), stop(index + 1)];
		const turn = rotation(pose.yaw + pose.tilt[1] * 0.5, PITCH + pose.tilt[0] * 0.4);
		drawLight(a, b, mix, turn);
		gl.bindFramebuffer(gl.FRAMEBUFFER, null);
		gl.viewport(0, 0, size.w, size.h);
		gl.clearColor(...ground, 1);
		gl.clear(gl.COLOR_BUFFER_BIT);
		gl.enable(gl.BLEND);
		gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
		gl.useProgram(point.p);
		[surface, lit].forEach((t, unit) => {
			gl.activeTexture(gl.TEXTURE0 + unit);
			gl.bindTexture(gl.TEXTURE_2D, t);
		});
		const u = point.at;
		gl.uniform1i(u.uPts, 0);
		gl.uniform1i(u.uLight, 1);
		gl.uniform2f(u.uRes, size.w, size.h);
		gl.uniform2f(u.uCells, size.cols, size.rows);
		const numbers = { uPR: size.ratio, uT: pose.time, uCell: size.cell, uMix: mix, uNp: count, uScroll: scrollY / innerHeight, uStill: motion ? 0 : 1, uPaper: paper ? 1 : 0, uLed: small ? 17 : 27 };
		for (const [name, value] of Object.entries(numbers)) gl.uniform1f(u[name], value);
		gl.uniformMatrix3fv(u.uR, false, turn);
		gl.uniform4fv(u.uAtA, a.place);
		gl.uniform4fv(u.uAtB, b.place);
		gl.uniform2fv(u.uClearA, a.clear);
		gl.uniform2fv(u.uClearB, b.clear);
		gl.uniform2iv(u.uA, a.shown);
		gl.uniform2iv(u.uB, b.shown);
		gl.uniform2fv(u.uMouse, pose.mouse);
		gl.uniform3fv(u.uInk, ink);
		gl.uniform3fv(u.uAcc, accent);
		gl.uniform3fv(u.uDim, dim);
		gl.drawArrays(gl.POINTS, 0, size.cols * size.rows * 4);
	};

	const frame = (now) => {
		queued = 0;
		if (!size.w) return;
		const seconds = Math.min(0.05, (now - last) / 1000);
		last = now;
		const gap = pose.to - pose.at;
		if (!motion) pose.at = pose.to;
		else {
			if (Math.abs(gap) > 1.5) pose.at = pose.to - Math.sign(gap);
			const step = Math.min(Math.abs(gap), Math.max(Math.abs(gap) * seconds * 4, 0.0004), seconds / MORPH_SECONDS);
			pose.at += Math.sign(gap) * step;
			pose.time += seconds;
			pose.yaw += SPIN * seconds;
			pose.tilt = pose.tilt.map((v, i) => v + (pose.aim[i] - v) * Math.min(1, seconds * 4));
		}
		draw();
		if (motion && visible) kick();
	};
	const kick = () => {
		if (!queued) queued = requestAnimationFrame(frame);
	};

	const resize = () => {
		const ratio = Math.min(devicePixelRatio || 1, 2);
		const [w, h] = [Math.round(canvas.clientWidth * ratio), Math.round(canvas.clientHeight * ratio)];
		if (!w || !h) return;
		const base = (canvas.clientWidth < 600 ? 6 : 8) * ratio;
		const cell = Math.round(Math.max(base, Math.sqrt((w * h) / 36000)));
		Object.assign(size, { w, h, ratio, cell, cols: Math.ceil(w / cell), rows: Math.ceil(h / cell) });
		canvas.width = w;
		canvas.height = h;
		gl.bindTexture(gl.TEXTURE_2D, lit);
		gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, size.cols * 2, size.rows * 2, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
		gl.bindFramebuffer(gl.FRAMEBUFFER, buffer);
		gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, lit, 0);
		kick();
	};

	new ResizeObserver(resize).observe(canvas);
	new IntersectionObserver(([entry]) => {
		visible = entry.isIntersecting;
		if (visible) kick();
	}).observe(canvas);
	canvas.addEventListener("webglcontextlost", () => {
		visible = false;
		canvas.hidden = true;
	});
	addEventListener("pointermove", (event) => {
		if (event.pointerType !== "mouse" || !motion) return;
		const r = canvas.getBoundingClientRect();
		const [x, y] = [((event.clientX - r.left) / r.width) * 2 - 1, 1 - ((event.clientY - r.top) / r.height) * 2];
		pose.mouse = [x, y];
		pose.aim = [-y * 0.5, x * 0.5];
	}, { passive: true });
	document.documentElement.addEventListener("pointerleave", () => {
		pose.mouse = [9, 9];
		pose.aim = [0, 0];
	});

	return {
		/** Travels to a stop. Fractions are places between two stops. */
		go(to) {
			pose.to = Math.max(0, Math.min(stops.length - 1, to));
			kick();
		},
		/** Shows every form in one material, or in its own again with null. */
		material(value) {
			pose.force = value;
			kick();
		},
		move(on) {
			motion = on;
			kick();
		},
	};
};
