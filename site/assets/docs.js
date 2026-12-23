// The docs pages: the list of pages, the list of headings, and the view on the cover.
import { DOCS } from "./docs-list.js";
import { createMenu } from "./menu.js";
import { createSpace, MATERIALS } from "./space.js";

const here = location.pathname.replace(/\.html$/, "").replace(/\/index$/, "/");
const link = (href, text) => Object.assign(document.createElement("a"), { href, textContent: text });

const side = document.querySelector("#side");
side.replaceChildren(...DOCS.map(([href, title]) => {
	const a = link(href, title);
	if (href === here) a.setAttribute("aria-current", "page");
	return a;
}));
// On a phone the list is one row that scrolls sideways.
const open = side.querySelector("[aria-current]");
if (open) side.scrollLeft = open.offsetLeft - side.offsetLeft;

const toc = document.querySelector("#toc");
const heads = [...document.querySelectorAll("article h2[id]")];
if (heads.length > 1) toc.append(...heads.map((head) => link(`#${head.id}`, head.textContent)));
const mark = () => {
	const now = heads.findLast((head) => head.getBoundingClientRect().top < innerHeight * 0.35);
	for (const a of toc.children) a.toggleAttribute("data-now", a.hash === `#${now?.id}`);
};
addEventListener("scroll", mark, { passive: true });
mark();

// A box that scrolls sideways must be reachable without a mouse.
for (const box of document.querySelectorAll("article pre, article .scroll")) {
	if (box.scrollWidth > box.clientWidth) box.tabIndex = 0;
}

const index = DOCS.findIndex(([href]) => href === here);
const next = DOCS[index + 1];
if (next) {
	const a = link(next[0], next[1]);
	a.className = "next";
	a.prepend(Object.assign(document.createElement("span"), { textContent: "Next" }));
	document.querySelector("article").append(a);
}

const canvas = document.querySelector("#scene");
const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
// Each page looks at its own planet: another place, another material, every second one in the cool colours.
const view = (a) => [a > 1.05
	? { planet: [a * 4.1, -3.4 + (index % 3) * 1.3, -9, 2.7 + (index % 4) * 0.3], ships: [[a * 1.15, 1.1, -5, 0.55]], cool: index % 2, shade: 0.7 }
	: { planet: [2.6, 4.2, -9, 1.9 + (index % 4) * 0.2], ships: [[-0.2, 1.75, -5, 0.36]], cool: index % 2, shade: 0.8 }];
if (!createSpace(canvas, view, { material: MATERIALS[(index + 4) % MATERIALS.length], still })) canvas.classList.add("photo");
createMenu().classList.add("small");
