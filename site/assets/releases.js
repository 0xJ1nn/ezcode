// Release pages: heading highlights, overflowing table focus, cover view, and menu.
import { createMenu } from "./menu.js";
import { createSpace, MATERIALS } from "./space.js";

const toc = document.querySelector("#toc");
const heads = [...document.querySelectorAll("article h2[id], article h3[id]")];
if (toc && heads.length > 1) {
	toc.append(...heads.map((head) => Object.assign(document.createElement("a"), {
		href: `#${head.id}`,
		textContent: head.textContent,
	})));
	const mark = () => {
		const now = heads.findLast((head) => head.getBoundingClientRect().top < innerHeight * 0.35);
		for (const a of toc.children) a.toggleAttribute("data-now", a.hash === `#${now?.id}`);
	};
	addEventListener("scroll", mark, { passive: true });
	mark();
}

for (const box of document.querySelectorAll("article pre, article .scroll")) {
	if (box.scrollWidth > box.clientWidth) box.tabIndex = 0;
}

const canvas = document.querySelector("#scene");
if (canvas) {
	const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
	const seed = [...location.pathname].reduce((sum, ch) => sum + ch.charCodeAt(0), 0);
	const view = (a) => [a > 1.05
		? { planet: [a * 4.1, -3.4 + (seed % 3) * 1.3, -9, 2.7 + (seed % 4) * 0.3], ships: [[a * 1.15, 1.1, -5, 0.55]], cool: seed % 2, shade: 0.7 }
		: { planet: [2.6, 4.2, -9, 1.9 + (seed % 4) * 0.2], ships: [[-0.2, 1.75, -5, 0.36]], cool: seed % 2, shade: 0.8 }];
	if (!createSpace(canvas, view, { material: MATERIALS[seed % MATERIALS.length], still })) canvas.classList.add("photo");
}

createMenu().classList.add("small");
