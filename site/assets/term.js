// Plays a recording of `ez`: rows of styled text that change over time. Recorded, not filmed, so it stays sharp.

const ANSI = ["#1C1C1E", "#FF6B6B", "#3DDC97", "#FFB547", "#5B8CFF", "#A98BFF", "#4FD8FF", "#BDBDC2", "#5E5E64", "#FF6B6B", "#3DDC97", "#FFB547", "#5B8CFF", "#FF8FC7", "#4FD8FF", "#F4F4F4"];
const INK = "#F4F4F4";
const PAPER = "#050505";
const BIT = { bold: 2, dim: 4, italic: 8, underline: 16, strike: 32, reverse: 128 };
const HOLD = 3200;
/** Columns and rows of the recordings. */
const SIZES = { slim: [46, 30], wide: [112, 32] };
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const files = new Map();

const load = (name) => {
	if (!files.has(name)) files.set(name, fetch(`/assets/clips/${name}.json`).then((r) => (r.ok ? r.json() : Promise.reject(new Error(`${name}: ${r.status}`)))));
	return files.get(name);
};
const paint = (color, fallback) => (color ? (color[0] === "c" ? ANSI[+color.slice(1)] || fallback : color) : fallback);

const css = ([fg, bg, bits]) => {
	let [front, back] = [paint(fg, INK), paint(bg, "")];
	if (bits & BIT.reverse) [front, back] = [back || PAPER, front];
	const rules = [`color:${front}`];
	if (back) rules.push(`background:${back}`);
	if (bits & BIT.bold) rules.push("font-weight:600");
	if (bits & BIT.dim) rules.push("opacity:.6");
	if (bits & BIT.italic) rules.push("font-style:italic");
	const lines = [bits & BIT.underline && "underline", bits & BIT.strike && "line-through"].filter(Boolean);
	if (lines.length) rules.push(`text-decoration:${lines.join(" ")}`);
	return rules.join(";");
};

/** Lines are drawn, not typed, so frames join from row to row in every browser. */
const LINES = { "─": "h", "━": "h b", "│": "v", "┃": "v b", "╭": "tl", "╮": "tr", "╰": "bl", "╯": "br" };

/** Anything a font may draw wider than a cell gets a cell of its own. */
const cells = (span, text) => {
	for (const part of text.match(/[\x20-\x7e]+|[^\x20-\x7e]/gu) || []) {
		if (part.codePointAt(0) < 127) span.append(part);
		else span.append(Object.assign(document.createElement("s"), { textContent: part, className: LINES[part] || "" }));
	}
};

const drawRow = (row, runs, styles) => {
	row.replaceChildren(...runs.map(([text, style]) => {
		const span = document.createElement("span");
		span.style.cssText = styles[style];
		cells(span, text);
		return span;
	}));
};

/**
 * Turns `<div class="term" data-clip="fix">` into a player. It runs while it is on screen, starts again after a
 * pause, and calls `ended` each time it reaches the end.
 */
export const createTerm = (root, { ended } = {}) => {
	const pre = root.querySelector("pre");
	const button = root.querySelector("button");
	const bar = root.querySelector(".run");
	let clip;
	let rows = [];
	let next = 0;
	let clock = 0;
	let last = 0;
	let queued = 0;
	let seen = false;
	let paused = calm.matches;
	let token = 0;

	const label = () => {
		if (button) button.textContent = paused ? "play" : "pause";
	};
	const length = () => clip.frames.at(-1)[0];
	const apply = (until) => {
		const changed = new Map();
		for (; next < clip.frames.length && clip.frames[next][0] <= until; next++) for (const [y, runs] of Object.entries(clip.frames[next][1])) changed.set(+y, runs);
		for (const [y, runs] of changed) drawRow(rows[y], runs, clip.css);
	};
	const rewind = () => {
		next = 0;
		clock = 0;
		apply(0);
	};
	const tick = (now) => {
		queued = 0;
		if (!clip || paused || !seen) return;
		clock += Math.min(100, now - last);
		last = now;
		apply(clock);
		bar.style.transform = `scaleX(${Math.min(1, clock / length())})`;
		if (clock > length() + HOLD) {
			if (ended?.()) return;
			rewind();
		}
		run();
	};
	const run = () => {
		if (!queued) queued = requestAnimationFrame(tick);
	};
	const wake = () => {
		last = performance.now();
		run();
	};

	const sizeNow = () => (root.clientWidth < 640 ? "slim" : "wide");
	/** Takes up the recording's room at once, so the page does not move when it arrives. */
	const reserve = (size) => {
		pre.style.setProperty("--cols", SIZES[size][0]);
		pre.style.setProperty("--rows", SIZES[size][1]);
		fit();
	};

	const show = async (name) => {
		const mine = ++token;
		const size = sizeNow();
		let loaded;
		try {
			loaded = await load(`${name}-${size}`);
		} catch (error) {
			console.warn("recording:", error.message);
			return;
		}
		if (mine !== token) return;
		clip = loaded;
		clip.css ||= clip.styles.map(css);
		root.dataset.clip = name;
		root.dataset.size = size;
		reserve(size);
		rows = Array.from({ length: clip.rows }, () => document.createElement("div"));
		pre.replaceChildren(...rows);
		rewind();
		if (calm.matches && paused) apply(Infinity);
		wake();
	};

	/** A whole number of pixels per line keeps the frames' vertical lines unbroken. */
	const fit = () => pre.style.setProperty("--lh", Math.round(parseFloat(getComputedStyle(pre).fontSize) * 1.25));
	new ResizeObserver(() => {
		if (!clip) return reserve(sizeNow());
		const size = sizeNow();
		if (size !== root.dataset.size) show(root.dataset.clip);
		else fit();
	}).observe(root);
	new IntersectionObserver(([entry]) => {
		seen = entry.isIntersecting;
		if (seen && !clip) show(root.dataset.clip);
		if (seen) wake();
	}, { threshold: 0.15 }).observe(root);
	/** Draws each of the recording's characters once, off screen: finding a font for a symbol is slow and would hold up a scroll. */
	const warm = async () => {
		if (!clip) await show(root.dataset.clip);
		if (!clip || seen || calm.matches) return;
		const used = new Map();
		for (const [, changes] of clip.frames) for (const [text, style] of Object.values(changes).flat()) {
			if (!used.has(style)) used.set(style, new Set());
			for (const character of text) used.get(style).add(character);
		}
		drawRow(rows[0], [...used].map(([style, characters]) => [[...characters].join(""), style]), clip.css);
		pre.getBoundingClientRect();
		rewind();
	};

	// Loaded and drawn once while the reader is still a screen away, so nothing has to be fetched or measured during the scroll.
	const near = new IntersectionObserver(([entry]) => {
		if (!entry.isIntersecting) return;
		near.disconnect();
		document.fonts.ready.then(() => (window.requestIdleCallback ?? setTimeout)(warm));
	}, { rootMargin: "100% 0px" });
	near.observe(root);
	button?.addEventListener("click", () => {
		paused = !paused;
		if (!paused && next >= clip.frames.length) rewind();
		label();
		wake();
	});
	label();

	return {
		show,
		pause(on) {
			paused = on;
			label();
			wake();
		},
		get paused() {
			return paused;
		},
	};
};
