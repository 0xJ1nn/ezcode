// The sponsorship goal: twenty blocks that fill as sponsors join, also while the page is open.
const BLOCKS = 20;
const EVERY = 60_000;

const root = document.querySelector("#goal");
const bar = root.querySelector(".blocks");
const amount = root.querySelector("[data-amount]");
const note = root.querySelector("[data-note]");
let last = null;
let timer = 0;

for (let at = 0; at < BLOCKS; at++) {
	const block = document.createElement("i");
	block.style.setProperty("--at", at);
	bar.append(block);
}

const money = (value) => `$${value.toLocaleString("en-US", { maximumFractionDigits: 2 })}`;

const thanks = (goal) => {
	const joined = goal.sponsors.filter((name) => !last.sponsors.includes(name));
	if (joined.length) return `Thank you, ${joined.map((name) => `@${name}`).join(", ")}.`;
	return goal.percent > last.percent ? "The goal just moved. Thank you." : "";
};

const show = (goal) => {
	const full = (Math.min(goal.percent, 100) / 100) * BLOCKS;
	[...bar.children].forEach((block, at) => {
		block.style.setProperty("--fill", Math.min(1, Math.max(0, full - at)));
		block.classList.toggle("next", at === Math.floor(full));
	});
	// GitHub gives whole percents, which are exact dollars only up to a goal of $100.
	const reached = goal.target <= 100 ? money((goal.target * goal.percent) / 100) : `${goal.percent}%`;
	amount.textContent = `${reached} of ${money(goal.target)} a month`;
	bar.setAttribute("aria-valuenow", Math.min(goal.percent, 100));
	bar.setAttribute("aria-valuetext", amount.textContent);
	const thank = last ? thanks(goal) : "";
	const done = goal.percent >= 100 ? "Goal reached." : "";
	if (thank || done) note.textContent = [done, thank || "Thank you."].filter(Boolean).join(" ");
	else if (!last || last.percent >= 100) note.textContent = `${money(goal.target / BLOCKS)} a month fills one block.`;
	last = goal;
};

const load = async () => {
	if (document.hidden) return;
	const answer = await fetch("/api/goal").catch(() => null);
	if (answer?.ok) show(await answer.json());
};

new IntersectionObserver(([entry]) => {
	clearInterval(timer);
	if (!entry.isIntersecting) return;
	load();
	timer = setInterval(load, EVERY);
}).observe(root);
