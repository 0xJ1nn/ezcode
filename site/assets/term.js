/* Plays the terminal screens. A figure names its frames in data-term; assets/term/<name>.json holds
   them as rows of [text, style], so the terminal on the page is real text. */
const STILL = matchMedia("(prefers-reduced-motion: reduce)");
const NARROW = matchMedia("(max-width: 900px)");
const FONT = '14px "Geist Mono"';

const escape = (text) => text.replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c]);

/** Says whether a glyph comes from a fallback font, so it can be pinned to one cell. */
const measureCells = () => {
	const canvas = document.createElement("canvas").getContext("2d");
	canvas.font = FONT;
	const width = (c) => canvas.measureText(c).width;
	const seen = new Map();
	return (c) => {
		if (!seen.has(c)) seen.set(c, Math.abs(width(c) - width("M")) > 0.01);
		return seen.get(c);
	};
};

const rowHtml = (runs) =>
	runs
		.map(([text, style]) => {
			const body = [...text].map((c) => (isOdd(c) ? `<i>${escape(c)}</i>` : escape(c))).join("");
			const names = style.split(" ").filter(Boolean);
			return names.length ? `<span class="${names.map((name) => `t-${name}`).join(" ")}">${body}</span>` : body;
		})
		.join("");

const loadFrames = async (name) => {
	const response = await fetch(`assets/term/${name}.json`);
	if (!response.ok) throw new Error(`no frames for ${name}`);
	return response.json();
};

const button = (label, onClick) => {
	const el = document.createElement("button");
	el.type = "button";
	el.textContent = label;
	el.addEventListener("click", onClick);
	return el;
};

const mount = (figure) => {
	const screen = figure.querySelector("pre");
	const { term, termNarrow, rest, loop } = figure.dataset;
	let data;
	let rows = [];
	let scene = STILL.matches ? Number(rest ?? 0) : 0;
	let frame = 0;
	let timer = 0;
	let playing = !STILL.matches;
	let inView = false;
	let chapters = [];
	let toggle;

	const draw = () => {
		const { frames, running } = data.scenes[scene];
		for (const [row, line] of frames[frame][1]) rows[row].innerHTML = rowHtml(data.lines[line]);
		screen.classList.toggle("running", running && playing);
		chapters.forEach((el, i) => el.setAttribute("aria-current", String(i === scene)));
	};
	const show = (next) => {
		scene = next;
		frame = 0;
		draw();
	};
	const setPlaying = (on) => {
		playing = on;
		if (toggle) toggle.textContent = on ? "Pause" : "Play";
		schedule();
	};
	const advance = () => {
		const { frames } = data.scenes[scene];
		if (frame + 1 < frames.length) {
			frame++;
			draw();
		} else if (scene + 1 < data.scenes.length) show(scene + 1);
		else if (loop !== undefined) show(0);
		else {
			setPlaying(false);
			draw();
			return;
		}
		schedule();
	};
	const schedule = () => {
		clearTimeout(timer);
		if (data && playing && inView) timer = setTimeout(advance, data.scenes[scene].frames[frame][0]);
	};
	const start = async () => {
		const next = await loadFrames(NARROW.matches && termNarrow ? termNarrow : term);
		// The font comes in subsets, so ask for the glyphs on this screen before measuring them.
		const glyphs = next.lines.flatMap((runs) => runs.map(([text]) => text)).join("");
		await document.fonts.load(FONT, glyphs);
		data = next;
		const [columns, height] = data.size;
		screen.style.setProperty("--cols", columns);
		screen.style.setProperty("--rows", height);
		rows = Array.from({ length: height }, () => document.createElement("span"));
		screen.replaceChildren(...rows.flatMap((row) => [row, "\n"]));
		show(scene);
		schedule();
	};
	const addControls = () => {
		chapters = data.scenes.map(({ name }, i) =>
			button(name, () => {
				setPlaying(false);
				show(i);
			}),
		);
		toggle = button(playing ? "Pause" : "Play", () => {
			const atEnd = scene === data.scenes.length - 1 && frame === data.scenes[scene].frames.length - 1;
			if (!playing && atEnd) scene = frame = 0;
			setPlaying(!playing);
			draw();
		});
		toggle.className = "toggle";
		figure.querySelector(".chapters").replaceChildren(...chapters, toggle);
	};

	const loader = new IntersectionObserver(
		async (entries) => {
			if (!entries.at(-1).isIntersecting) return;
			loader.disconnect();
			await start();
			if (data.scenes.length > 1) addControls();
			draw();
		},
		{ rootMargin: "400px" },
	);
	loader.observe(figure);
	new IntersectionObserver(
		(entries) => {
			inView = entries.at(-1).isIntersecting;
			schedule();
		},
		{ threshold: 0.2 },
	).observe(figure);
	if (termNarrow) NARROW.addEventListener("change", () => data && start());
};

const isOdd = measureCells();
for (const figure of document.querySelectorAll("[data-term]")) mount(figure);
