// The landing page: the object follows the scroll, the feature list drives its recording.
import { createMenu } from "./menu.js";
import { createScene, FORM, MATERIAL } from "./scene.js";
import { createTerm } from "./term.js";

const calm = matchMedia("(prefers-reduced-motion: reduce)");

/** One place for wide screens, one for tall ones. */
const place = (wide, tall) => (w, h) => (w / h > 1.05 ? wide : tall);
const { particles, led, halftone, dust } = MATERIAL;
const STOPS = [
	{ material: dust },
	place({ material: particles, form: FORM.cube, x: 0.42, y: -0.02, size: 1.5, clear: [-0.05, 0.22] }, { material: particles, form: FORM.cube, x: 0.08, y: 0.42, size: 0.72 }),
	place({ material: led, form: FORM.cube, x: 0.44, y: 0.1, size: 1.45, clear: [0, 0.2] }, { material: led, form: FORM.cube, x: 0.1, y: 0.42, size: 0.68, alpha: 0.3 }),
	{ material: dust },
	{ material: dust },
	place({ material: halftone, form: FORM.crew, x: 0.45, y: 0, size: 1.5, clear: [-0.1, 0.05] }, { material: halftone, form: FORM.crew, x: 0, y: 0.36, size: 0.72, alpha: 0.3 }),
	place({ material: particles, form: FORM.globe, x: 0.46, y: 0.2, size: 1.35, clear: [-0.05, 0.2] }, { material: particles, form: FORM.globe, x: 0.1, y: 0.36, size: 0.66, alpha: 0.3 }),
	place({ material: halftone, form: FORM.cube, x: -0.44, y: -0.04, size: 1.5, clear: [0.12, 0] }, { material: halftone, form: FORM.cube, x: 0, y: 0.36, size: 0.72, alpha: 0.3 }),
	{ material: dust },
	place({ material: particles, form: FORM.cube, x: 0, y: 0, size: 2.1, alpha: 0.5 }, { material: particles, form: FORM.cube, x: 0, y: 0.05, size: 0.95, alpha: 0.45 }),
];

const scene = createScene(document.querySelector("#scene"), STOPS, { still: calm.matches });
const sections = [...document.querySelectorAll("[data-stop]")];

/** The object travels while the edge between two sections crosses the middle of the screen. */
const follow = () => {
	const middle = innerHeight * 0.5;
	const reach = innerHeight * 0.32;
	let to = +sections[0].dataset.stop;
	for (const section of sections.slice(1)) {
		const edge = section.getBoundingClientRect().top;
		const share = Math.min(1, Math.max(0, (middle + reach - edge) / (2 * reach)));
		to += (+section.dataset.stop - to) * share;
	}
	scene.go(to);
};
if (scene) {
	addEventListener("scroll", follow, { passive: true });
	addEventListener("resize", follow);
	follow();
}

const RECORDINGS = {
	diff: "The diff viewer with two changed files, stepping through the changes.",
	rewind: "The rewind screen lists each message and shows which files and messages would be undone.",
	steer: "A message sent while the model reviews a folder is read before its next step.",
	modes: "A test run waits for an answer, is allowed once, and then the mode changes from Build to Auto and Ask.",
	models: "The model picker: ready-made sets, a search across all models, and the list of providers.",
	slash: "Typing a slash lists the commands, and typing an at sign finds files in the project.",
	script: "ez -p prints an answer in a shell, and ez --json pipes its events into jq.",
};
const picks = [...document.querySelectorAll("[data-pick]")];
const panel = document.querySelector("#feature");
let chosen = false;
const terms = [];

const choose = (button) => {
	for (const other of picks) {
		other.setAttribute("aria-selected", String(other === button));
		other.tabIndex = other === button ? 0 : -1;
	}
	panel.querySelector("pre").setAttribute("aria-label", `Recording: ${RECORDINGS[button.dataset.pick]}`);
	feature.show(button.dataset.pick);
};
const feature = createTerm(panel, {
	ended() {
		if (chosen) return false;
		const now = picks.findIndex((button) => button.getAttribute("aria-selected") === "true");
		choose(picks[(now + 1) % picks.length]);
		return true;
	},
});
terms.push(feature);
picks.forEach((button, index) => {
	button.setAttribute("aria-controls", "feature");
	button.addEventListener("click", () => {
		chosen = true;
		choose(button);
	});
	button.addEventListener("keydown", (event) => {
		const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[event.key];
		if (!step) return;
		event.preventDefault();
		const next = picks[(index + step + picks.length) % picks.length];
		next.focus();
		next.click();
	});
});
choose(picks[0]);
for (const root of document.querySelectorAll(".term:not(#feature)")) terms.push(createTerm(root));

let moving = !calm.matches;
const dock = createMenu(["Look", [
	["/particles", "draw the object in particles", () => scene?.material(particles)],
	["/led", "draw it as an LED cube", () => scene?.material(led)],
	["/halftone", "draw it in halftone", () => scene?.material(halftone)],
	["/mix", "all three, as you scroll", () => scene?.material(null)],
	["/motion", "stop or start everything that moves", () => {
		moving = !moving;
		scene?.move(moving);
		for (const term of terms) term.pause(!moving);
	}],
]]);
const shrink = () => dock.classList.toggle("small", scrollY > innerHeight * 0.4);
addEventListener("scroll", shrink, { passive: true });
shrink();
