// The docs pages: the list of pages, the list of headings, and the object on the cover.
import { DOCS } from "./docs-list.js";
import { createMenu } from "./menu.js";
import { createScene, FORM, MATERIAL } from "./scene.js";

const here = location.pathname.replace(/\.html$/, "").replace(/\/index$/, "/");
const link = (href, text) => Object.assign(document.createElement("a"), { href, textContent: text });

const side = document.querySelector("#side");
side.replaceChildren(...DOCS.map(([href, title]) => {
	const a = link(href, title);
	if (href === here) a.setAttribute("aria-current", "page");
	return a;
}));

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
createScene(canvas, [{ material: MATERIAL.halftone, form: FORM[canvas.dataset.form], size: 1.1 }], { paper: true, still });
createMenu().classList.add("small");
