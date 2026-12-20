/* A small terminal, drawn as text. A scene is a script that changes a state over time and a view
   that turns the state into rows of [text, style]; the stage fits both to the width it has. */
const SPINNER = [..."⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏"];
const TICK = 40;

const escape = (text) =>
	text
		.replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c])
		// These can come from a fallback font, so each is pinned to one cell.
		.replace(/[\u2800-\u28ff✓✗●○⏎⇧⇥]/g, "<i>$&</i>");

export const width = (segs) => segs.reduce((n, [text]) => n + [...text].length, 0);

/** Cuts or pads a row to exactly `w` cells. */
export const fit = (segs, w) => {
	const out = [];
	let room = w;
	for (const [text, style = ""] of segs) {
		const chars = [...text];
		if (chars.length > room) {
			if (room > 0) out.push([`${chars.slice(0, room - 1).join("")}…`, style]);
			return out;
		}
		out.push([text, style]);
		room -= chars.length;
	}
	return room > 0 ? [...out, [" ".repeat(room), ""]] : out;
};

/** A row with one part on the left and one on the right. */
export const split = (left, right, w) => [...fit(left, w - width(right)), ...right];

export const wrap = (text, w) => {
	const lines = [""];
	for (const word of text.split(" ")) {
		const line = lines.at(-1);
		if (!line) lines[lines.length - 1] = word;
		else if (line.length + 1 + word.length <= w) lines[lines.length - 1] = `${line} ${word}`;
		else lines.push(word);
	}
	return lines;
};

const edge = (w, [from, to], style, left, right) => {
	const start = [[`${from}─`, style], ...(left.length ? [[" ", style], ...left, [" ", style]] : [])];
	const end = [...(right.length ? [[" ", style], ...right, [" ", style]] : []), [`─${to}`, style]];
	return [...start, ["─".repeat(Math.max(0, w - width(start) - width(end))), style], ...end];
};

/** A bordered pane `w` cells wide around rows of w - 4. */
export const pane = (w, { title = [], foot = [], keys = [], style = "line" }, rows) => [
	edge(w, "╭╮", style, title, []),
	...rows.map((row) => [["│ ", style], ...fit(row, w - 4), [" │", style]]),
	edge(w, "╰╯", style, foot, keys),
];

export const promptPane = (w, text) =>
	pane(w, { foot: [["Build", "ink"], [" ⇧⇥", "dim"]], keys: [["@ / !", "dim"]] }, [
		[["ez › ", "acc"], ...(text ? [[text, "ink"], ["▌", "acc"]] : [["▌", "acc"], ["Ask, or type / for commands", "dim"]])],
	]);

const rowHtml = (row) =>
	row
		.map(([text, style = ""]) => {
			const names = style.split(" ").filter(Boolean);
			return names.length ? `<span class="${names.map((name) => `t-${name}`).join(" ")}">${escape(text)}</span>` : escape(text);
		})
		.join("");

class Stopped extends Error {}

/** Runs one scene in one <pre>. Time only passes while the stage is on screen and not paused. */
export class Stage {
	#screen;
	#scene;
	#state;
	#run = 0;
	#waiting;
	#shown = [];
	#rows = [];
	#clock = 0;
	#visible = false;

	constructor(screen, scene) {
		this.#screen = screen;
		this.#scene = scene;
		this.#state = scene.start({});
		this.paused = false;
		this.still = false;
		this.#rows = Array.from({ length: scene.rows }, () => document.createElement("span"));
		screen.style.setProperty("--rows", scene.rows);
		screen.replaceChildren(...this.#rows.flatMap((row) => [row, "\n"]));
		new ResizeObserver(() => this.#draw()).observe(screen);
		new IntersectionObserver((entries) => {
			this.#visible = entries.at(-1).isIntersecting;
		}).observe(screen);
		setInterval(() => this.#tick(), TICK);
	}

	/** Starts the scene from the top. With `still` set it jumps to the last state and stays there. */
	async play(options = {}) {
		const run = ++this.#run;
		this.#waiting = undefined;
		const check = () => {
			if (run !== this.#run) throw new Stopped();
		};
		const io = {
			set: (patch) => {
				check();
				Object.assign(this.#state, patch);
				this.#draw();
			},
			wait: async (ms) => {
				check();
				if (!this.still) await new Promise((resolve) => (this.#waiting = { left: ms, resolve }));
				check();
			},
			type: async (key, text) => {
				for (let n = 1; n <= text.length; n++) {
					io.set({ [key]: text.slice(0, n) });
					await io.wait(text[n - 1] === " " ? 70 : 40);
				}
			},
		};
		try {
			do {
				this.#state = this.#scene.start(options);
				await this.#scene.script(this.#state, io, options);
				await io.wait(this.#scene.rest ?? 4000);
				options.onEnd?.();
			} while (!this.still && this.#scene.loop !== false);
		} catch (error) {
			if (!(error instanceof Stopped)) throw error;
		}
	}

	#tick() {
		if (!this.#visible || this.paused) return;
		this.#clock += TICK;
		if (this.#waiting && (this.#waiting.left -= TICK) <= 0) {
			const { resolve } = this.#waiting;
			this.#waiting = undefined;
			resolve();
		}
		if (this.#clock % 80 === 0) this.#draw();
	}

	#draw() {
		const style = getComputedStyle(this.#screen);
		const cell = Number.parseFloat(style.fontSize) * 0.6;
		const room = this.#screen.clientWidth - Number.parseFloat(style.paddingLeft) * 2;
		const cols = Math.max(30, Math.floor(room / cell + 0.01));
		const spin = SPINNER[Math.floor(this.#clock / 80) % SPINNER.length];
		const view = this.#scene.view(this.#state, cols, spin);
		for (const [i, row] of this.#rows.entries()) {
			const html = rowHtml(view[i] ?? []);
			if (html !== this.#shown[i]) row.innerHTML = this.#shown[i] = html;
		}
	}
}
