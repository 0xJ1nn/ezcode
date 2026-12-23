// The landing page: the flight follows the scroll, the feature list drives its recording.
import { flight, LOOKS } from "./flight.js";
import { createMenu } from "./menu.js";
import { createSpace, MATERIALS } from "./space.js";
import { createTerm } from "./term.js";

const calm = matchMedia("(prefers-reduced-motion: reduce)");

const sections = [...document.querySelectorAll("[data-stop]")];
const canvas = document.querySelector("#scene");
const scene = createSpace(canvas, flight, { material: calm.matches ? "liquid" : "ascii", still: calm.matches });
let own = null;
let stop = 0;
let marked = -1;
const rail = [...document.querySelectorAll(".rail a")];
const shells = [...document.querySelectorAll(".shell")];
const look = () => scene?.material(own ?? LOOKS[Math.round(stop)]);

/** The ship travels while the edge between two sections crosses the middle of the screen. */
const follow = () => {
	const middle = innerHeight * 0.5;
	const reach = innerHeight * 0.32;
	stop = +sections[0].dataset.stop;
	for (const section of sections.slice(1)) {
		const edge = section.getBoundingClientRect().top;
		const share = Math.min(1, Math.max(0, (middle + reach - edge) / (2 * reach)));
		stop += (+section.dataset.stop - stop) * share;
	}
	const covered = shells.some((shell) => {
		const { top, bottom } = shell.getBoundingClientRect();
		return top <= 62 && bottom >= innerHeight;
	});
	scene?.go(stop, covered);
	look();
	if (marked === Math.round(stop)) return;
	marked = Math.round(stop);
	for (const link of rail) {
		if (document.querySelector(link.hash).dataset.stop === String(marked)) link.setAttribute("aria-current", "true");
		else link.removeAttribute("aria-current");
	}
};
const begin = () => {
	addEventListener("scroll", follow, { passive: true });
	addEventListener("resize", follow);
	follow();
};
if (scene) {
	// The page opens in the terminal's own letters, then turns to metal.
	if (scrollY > 10 || calm.matches) begin();
	else setTimeout(begin, 1400);
	// A click on open sky changes the material from that point.
	addEventListener("click", (event) => {
		if (event.target.closest("a,button,summary,details[open] p,.shell,.rail,dialog,.top,.foot") || getSelection().toString()) return;
		own = MATERIALS[(MATERIALS.indexOf(own ?? LOOKS[Math.round(stop)]) + 1) % MATERIALS.length];
		scene.material(own, event.clientX, event.clientY);
	});
} else {
	canvas.classList.add("photo");
	begin();
}

const RECORDINGS = {
	diff: "The diff viewer with two changed files, stepping through the changes.",
	rewind: "The rewind screen lists each message and shows which files and messages would be undone.",
	steer: "A message sent while the model reviews a folder is read before its next step.",
	modes: "In Ask mode, ez asks before two edits and a test run, and each is allowed once. Then the mode changes to Build, Auto and Bypass.",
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
document.fonts.ready.then(async () => {
	for (const term of terms) await term.warm();
});

let moving = !calm.matches;
const dock = createMenu(["Look", [
	...[["ascii", "the terminal's own letters"], ["halftone", "dots, as in print"], ["particles", "grains of light"], ["led", "a wall of lights"], ["liquid", "smooth metal"]]
		.map(([name, about]) => [`/${name}`, about, () => { own = name; look(); }]),
	["/mix", "all five, as you scroll", () => { own = null; look(); }],
	["/motion", "stop or start everything that moves", () => {
		moving = !moving;
		scene?.move(moving);
		for (const term of terms) term.pause(!moving);
	}],
]]);
const shrink = () => dock.classList.toggle("small", scrollY > innerHeight * 0.4);
addEventListener("scroll", shrink, { passive: true });
shrink();
