/* Wires the landing page terminals: workflow picker, crew persona picker, custom workflow composer, and bento stages. */
import { ANSWERS } from "./answers.js";
import { Stage } from "./term.js";
import { CREWS, WORKFLOWS, workflowOf, workflowScene } from "./workflows.js";

const STILL = matchMedia("(prefers-reduced-motion: reduce)");
const hero = new Stage(document.querySelector("[data-workflow-screen]"), workflowScene);
const answers = [...document.querySelectorAll("[data-answer]")].map((el) => new Stage(el, ANSWERS[el.dataset.answer]));
const stages = [hero, ...answers];
const wfChips = [...document.querySelectorAll("[data-workflow]")];
const crewChips = [...document.querySelectorAll("[data-crew]")];
const form = document.querySelector("[data-own-workflow]");
const motion = [...document.querySelectorAll("[data-motion]")];
const winPath = document.querySelector("[data-win-path]");
const winCrew = document.querySelector("[data-win-crew]");
const winWf = document.querySelector("[data-win-wf]");

let currentCrew = "systems";
let currentWorkflow = "build";
let customWorkflow = null;
let picked = false;

const syncChrome = (crew, wf) => {
	winPath.textContent = crew.folder;
	winCrew.textContent = crew.label;
	winWf.textContent = wf.label;
	for (const chip of wfChips) chip.setAttribute("aria-pressed", String(!customWorkflow && chip.dataset.workflow === currentWorkflow));
	for (const chip of crewChips) chip.setAttribute("aria-pressed", String(chip.dataset.crew === currentCrew));
};

const runHero = () => {
	const crew = CREWS[currentCrew];
	const wf = customWorkflow ?? WORKFLOWS[currentWorkflow];
	syncChrome(crew, wf);
	hero.play({
		crew,
		workflow: wf,
		onEnd: () => {
			if (hero.still) return;
			if (!picked && !customWorkflow) {
				const names = Object.keys(WORKFLOWS);
				currentWorkflow = names[(names.indexOf(currentWorkflow) + 1) % names.length];
			}
			runHero();
		},
	});
};

const setMoving = (moving) => {
	for (const stage of stages) stage.paused = !moving;
	for (const button of motion) button.textContent = moving ? "Pause" : "Play";
};

for (const chip of wfChips) {
	chip.addEventListener("click", () => {
		picked = true;
		customWorkflow = null;
		currentWorkflow = chip.dataset.workflow;
		setMoving(!hero.still);
		runHero();
	});
}

for (const chip of crewChips) {
	chip.addEventListener("click", () => {
		picked = true;
		currentCrew = chip.dataset.crew;
		setMoving(!hero.still);
		runHero();
	});
}

form.addEventListener("submit", (event) => {
	event.preventDefault();
	const names = form.elements.stages.value.split(",").map((name) => name.trim()).filter(Boolean);
	if (!names.length) return form.elements.stages.focus();
	picked = true;
	customWorkflow = workflowOf(names);
	setMoving(!hero.still);
	runHero();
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
	runHero();
	for (const stage of answers) stage.play();
};

for (const stage of stages) stage.still = STILL.matches;
setMoving(!STILL.matches);
start();
