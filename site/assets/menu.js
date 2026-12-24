// The page's menu works like the prompt in `ez`: press / and type where to go.
import { DOCS } from "./docs-list.js";

const GITHUB = "https://github.com/0xJ1nn/ezcode";
const PLACES = [
	["This site", [
		["/home", "the front page", "/"],
		["/speed", "start time, memory and disk, measured", "/#rust"],
		["/demo", "from a bug report to a reviewed diff", "/#fix"],
		["/layout", "panels, widths and styles", "/#layout"],
		["/tabs", "every session is a tab", "/#sessions"],
		["/server", "close the terminal, the turn goes on", "/#server"],
		["/features", "review, rewind, steering and more", "/#features"],
		["/compare", "next to opencode, Claude Code, Codex and pi", "/#compare"],
		["/crew", "for the big jobs, planned for v0.2", "/#crew"],
		["/desktop", "a native app, planned after the terminal", "/#desktop"],
		["/faq", "short answers", "/#faq"],
		["/install", "build it from source", "/#install"],
	]],
	["Docs", DOCS.map(([href, , about]) => [href.replace(/\/$/, ""), about, href])],
	["Project", [
		["/github", "star it, read the code", GITHUB],
		["/roadmap", "what ships when", `${GITHUB}/blob/main/docs/roadmap.md`],
		["/releases", "watch for the first one", `${GITHUB}/releases`],
		["/sponsor", "keep it going", "https://github.com/sponsors/0xJ1nn"],
		["/issues", "report a bug or ask for something", `${GITHUB}/issues`],
	]],
];

const make = (tag, props = {}, ...children) => {
	const node = Object.assign(document.createElement(tag), props);
	node.append(...children);
	return node;
};

/** Adds the prompt and its menu to the page, and returns the prompt. `extra` is a group of commands that run instead of going somewhere. */
export const createMenu = (extra) => {
	const groups = extra ? [...PLACES, extra] : PLACES;
	const list = make("ul", { id: "places" });
	list.setAttribute("role", "listbox");
	list.setAttribute("aria-label", "Commands");
	const input = make("input", { type: "search", placeholder: "type a command", autocomplete: "off", spellcheck: false });
	for (const [name, value] of Object.entries({ role: "combobox", "aria-label": "Go to", "aria-controls": "places", "aria-expanded": "true", "aria-autocomplete": "list" })) input.setAttribute(name, value);
	const form = make("form", {}, make("span", { textContent: "ez ›" }), input, make("kbd", { textContent: "esc" }));
	const dialog = make("dialog", { className: "menu" }, list, form);
	dialog.setAttribute("aria-label", "Menu");
	const dock = make("button", { type: "button", className: "dock" }, make("b", { textContent: "ez ›" }), make("i"), make("span", { textContent: "go anywhere" }), make("span", { textContent: "/" }));
	dock.title = "Open the menu";
	dock.setAttribute("aria-keyshortcuts", "/");
	document.body.append(dock, dialog);

	let options = [];
	let picked = 0;
	const pick = (index) => {
		if (!options.length) return;
		picked = (index + options.length) % options.length;
		options.forEach((o, i) => o.node.setAttribute("aria-selected", String(i === picked)));
		options[picked].node.scrollIntoView({ block: "nearest" });
		input.setAttribute("aria-activedescendant", options[picked].node.id);
	};
	const go = (option) => {
		if (!option) return;
		dialog.close();
		if (typeof option.target === "function") option.target();
		else location.href = option.target;
	};
	const render = () => {
		const words = input.value.toLowerCase().replace(/^\//, "").trim();
		options = [];
		const nodes = [];
		for (const [title, entries] of groups) {
			const found = entries.filter(([name, about]) => `${name} ${about}`.toLowerCase().includes(words));
			if (!found.length) continue;
			nodes.push(make("li", { textContent: title }));
			nodes.at(-1).setAttribute("role", "presentation");
			for (const [name, about, target] of found) {
				const node = make("li", { id: `place-${options.length}` }, make("b", { textContent: name }), make("span", { textContent: about }));
				node.setAttribute("role", "option");
				const option = { node, target };
				node.addEventListener("click", () => go(option));
				options.push(option);
				nodes.push(node);
			}
		}
		if (!options.length) nodes.push(make("li", { className: "none", textContent: "Nothing by that name." }));
		list.replaceChildren(...nodes);
		pick(0);
	};
	const open = () => {
		input.value = "";
		render();
		dialog.showModal();
		input.focus();
		list.scrollTop = 0;
	};

	// On a phone it would cover the text, so it leaves while the reader scrolls down. The styles decide where that applies.
	let last = scrollY;
	addEventListener("scroll", () => {
		if (Math.abs(scrollY - last) < 8) return;
		dock.classList.toggle("away", scrollY > last && scrollY > 80);
		last = scrollY;
	}, { passive: true });
	dock.addEventListener("click", open);
	input.addEventListener("input", render);
	form.addEventListener("submit", (event) => {
		event.preventDefault();
		go(options[picked]);
	});
	dialog.addEventListener("click", (event) => {
		if (event.target === dialog) dialog.close();
	});
	dialog.addEventListener("keydown", (event) => {
		const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
		if (!step) return;
		event.preventDefault();
		pick(picked + step);
	});
	addEventListener("keydown", (event) => {
		if (event.key !== "/" || event.metaKey || event.ctrlKey || event.altKey || dialog.open || event.target.closest?.("input,textarea,select,[contenteditable]")) return;
		event.preventDefault();
		open();
	});
	return dock;
};
