/* Wires the page's terminals: the crew picker in the hero, the six reasons and the motion button. */
import { ANSWERS } from "./answers.js";
import { CREWS, crewOf, crewScene } from "./crews.js";
import { Stage } from "./term.js";

const STILL = matchMedia("(prefers-reduced-motion: reduce)");
const hero = new Stage(document.querySelector("[data-crew-screen]"), crewScene);
const answers = [...document.querySelectorAll("[data-answer]")].map((el) => new Stage(el, ANSWERS[el.dataset.answer]));
const stages = [hero, ...answers];
const chips = [...document.querySelectorAll("[data-crew]")];
const form = document.querySelector("[data-own-crew]");
const motion = [...document.querySelectorAll("[data-motion]")];
let picked = false;

const playCrew = (name) => {
	for (const chip of chips) chip.setAttribute("aria-pressed", String(chip.dataset.crew === name));
	const names = Object.keys(CREWS);
	const next = names[(names.indexOf(name) + 1) % names.length];
	hero.play({ crew: CREWS[name], onEnd: () => hero.still || playCrew(picked ? name : next) });
};

const setMoving = (moving) => {
	for (const stage of stages) stage.paused = !moving;
	for (const button of motion) button.textContent = moving ? "Pause motion" : "Play motion";
};

for (const chip of chips) {
	chip.addEventListener("click", () => {
		picked = true;
		setMoving(!hero.still);
		playCrew(chip.dataset.crew);
	});
}
form.addEventListener("submit", (event) => {
	event.preventDefault();
	const names = form.elements.roles.value.split(",").map((name) => name.trim().slice(0, 16).trim()).filter(Boolean).slice(0, 4);
	if (!names.length) return form.elements.roles.focus();
	picked = true;
	for (const chip of chips) chip.setAttribute("aria-pressed", "false");
	const crew = crewOf(names);
	const play = () => hero.play({ crew, onEnd: () => hero.still || play() });
	setMoving(!hero.still);
	play();
});
for (const button of motion) {
	button.addEventListener("click", () => {
		const restart = hero.still;
		for (const stage of stages) stage.still = false;
		setMoving(restart || hero.paused);
		if (restart) start();
	});
}

const start = () => {
	playCrew("shop");
	for (const stage of answers) stage.play();
};
for (const stage of stages) stage.still = STILL.matches;
setMoving(!STILL.matches);
start();
