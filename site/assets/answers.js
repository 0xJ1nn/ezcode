/* The six reasons, each shown in a short scene. */
import { pane, promptPane, split, wrap } from "./term.js";

const line = (text) => [["── ", "line"], [text, "dim"], [" ──", "line"]];
const say = (who, model, w) => split([["● ", "acc"], [who, "ink b"]], [[model, "dim"]], w);
const text = (body, w, style = "ink") => wrap(body, w - 2).map((part) => [["  ", ""], [part, style]]);
const pad = (rows, n) => [...rows, ...Array.from({ length: Math.max(0, n - rows.length) }, () => [])];

/** Change the model halfway through a task. */
const model = {
	rows: 13,
	start: () => ({ prompt: "", said: "", switched: false, next: "" }),
	async script(state, io) {
		await io.type("said", "The handler is safe to retry now. Two tests left to write.");
		await io.wait(600);
		await io.type("prompt", "/model qwen3-coder");
		await io.wait(400);
		io.set({ prompt: "", switched: true });
		await io.wait(700);
		await io.type("next", "I can see the work so far. Writing the first of the two tests.");
	},
	view({ prompt, said, switched, next }, w) {
		const rows = [say("builder", "glm-4.6", w), ...text(said, w), []];
		if (switched) rows.push(line("switched to qwen3-coder, context kept"), [], say("builder", "qwen3-coder", w), ...text(next, w));
		return [...pad(rows, 10), ...promptPane(w, prompt)];
	},
};

/** Write a role of your own. */
const role = {
	rows: 13,
	start: () => ({ prompt: "", model: "", may: "", rule: "", hired: false, said: "" }),
	async script(state, io) {
		await io.type("model", "deepseek-v3.2");
		await io.type("may", "read, run tests");
		await io.type("rule", "Doubt every change. Ask for proof before you agree.");
		await io.wait(400);
		await io.type("prompt", "/hire skeptic");
		await io.wait(400);
		io.set({ prompt: "", hired: true });
		await io.wait(600);
		await io.type("said", "Where is the test for an expired link?");
	},
	view({ prompt, model, may, rule, hired, said }, w) {
		const file = [[["model  ", "dim"], [model, "ink"]], [["may    ", "dim"], [may, "ink"]], [], ...wrap(rule, w - 4).map((part) => [[part, "ink"]])];
		const rows = pane(w, { title: [["roles/", "dim"], ["skeptic.md", "ink b"]] }, pad(file, 5));
		rows.push(hired ? [["● ", "rose"], ["skeptic", "ink b"], [said ? `  ${said}` : "  joined the crew", said ? "ink" : "dim"]] : [], []);
		return [...pad(rows, 10), ...promptPane(w, prompt)];
	},
};

/** Work is checked, and fixed, before it is called done. */
const checks = {
	rows: 11,
	start: () => ({ list: [], said: "" }),
	async script(state, io) {
		const run = async (name, result, note) => {
			const others = state.list.filter((check) => check.name !== name);
			io.set({ list: [...others, { name, result: "busy", note: "checking" }] });
			await io.wait(1100);
			io.set({ list: [...others, { name, result, note }] });
			await io.wait(700);
		};
		await io.wait(500);
		await run("types", "failed", "1 error in cart.ts");
		io.set({ said: "builder fixes the type" });
		await run("types", "done", "no errors");
		await run("tests", "failed", "1 of 42 fails");
		io.set({ said: "builder fixes the code" });
		await run("tests", "done", "42 of 42 pass");
		io.set({ said: "reviewer reads the change" });
		await run("review", "done", "nothing to add");
		io.set({ said: "Done. Ready for you to look at." });
	},
	view({ list, said }, w, spin) {
		const marks = { busy: [spin, "acc"], done: ["✓", "ok"], failed: ["✗", "err"] };
		const rows = ["types", "tests", "review"].map((name) => {
			const { result, note } = list.find((check) => check.name === name) ?? {};
			return [marks[result] ?? ["○", "dim"], [` ${name.padEnd(9)}`, "ink b"], [note ?? "waiting", result === "failed" || result === "done" ? "ink" : "dim"]];
		});
		return pane(w, { title: [["before it says done", "ink b"]] }, [[], ...rows, [], [[said, "ink"]], [], [], []]);
	},
};

/** A set that only allows free models. */
const free = {
	rows: 11,
	start: () => ({ prompt: "", blocked: false, picked: false }),
	async script(state, io) {
		await io.wait(700);
		await io.type("prompt", "/model gpt-5");
		await io.wait(400);
		io.set({ prompt: "", blocked: true });
		await io.wait(2200);
		await io.type("prompt", "/model qwen3-coder");
		await io.wait(400);
		io.set({ prompt: "", picked: true });
	},
	view({ prompt, blocked, picked }, w) {
		const rows = [split([["set  ", "dim"], ["Free only", "ink b"]], [["$0.00", "ok"], [" spent", "dim"]], w), []];
		if (blocked) rows.push([["✗ ", "err"], ["gpt-5 has a price", "ink"]], ...text("Nobody in the crew can use it while Free only is on.", w, "dim"));
		if (picked) rows.push([], [["✓ ", "ok"], ["qwen3-coder", "ink"], ["  free", "ok"]]);
		return [...pad(rows, 8), ...promptPane(w, prompt)];
	},
};

/** A spending limit for the whole crew. */
const budget = {
	rows: 11,
	start: () => ({ spent: 0, ask: false, stopped: false }),
	async script(state, io) {
		await io.wait(700);
		for (const spent of [0.4, 1.1, 1.9, 2.7, 3.4, 4.1, 4.61]) {
			io.set({ spent });
			await io.wait(520);
		}
		io.set({ ask: true });
		await io.wait(3200);
		io.set({ ask: false, stopped: true });
	},
	view({ spent, ask, stopped }, w, spin) {
		const room = Math.max(8, w - 26);
		const full = Math.round((spent / 5) * room);
		const meter = [["today ", "dim"], ["█".repeat(full), ask ? "acc" : "ink"], ["░".repeat(room - full), "line"], [` $${spent.toFixed(2)} of $5.00`, "ink"]];
		const rows = [split([["limit  ", "dim"], ["the whole crew", "ink b"]], [[ask || stopped ? "waiting" : `${spin} working`, "dim"]], w), [], meter, []];
		if (ask) rows.push(...pane(w, { title: [["needs you", "acc b"], [" · budget", "ink"]], style: "acc" }, [...wrap("The next turn may pass the limit. Keep going?", w - 4).map((part) => [[part, "ink"]]), [], [[" n stop here ", "acc r"], ["  [", "line"], ["y", "ink b"], [" allow $2 more", "ink"], ["]", "line"]]]));
		if (stopped) rows.push([["✓ ", "ok"], ["stopped at $4.61", "ink"]], ...text("Nothing more is spent until you say so.", w, "dim"));
		return pad(rows, 11);
	},
};

/** Memory that is off until you turn it on, and is a file you can edit. */
const memory = {
	rows: 13,
	start: () => ({ prompt: "", on: false, notes: [], gone: false }),
	async script(state, io) {
		await io.wait(800);
		await io.type("prompt", "/memory on");
		await io.wait(400);
		io.set({ prompt: "", on: true });
		for (const note of ["uses pnpm, never npm", "tests go beside the file", "likes long names"]) {
			await io.wait(700);
			io.set({ notes: [...state.notes, note] });
		}
		await io.wait(900);
		await io.type("prompt", "/forget likes long names");
		await io.wait(400);
		io.set({ prompt: "", notes: state.notes.slice(0, 2) });
	},
	view({ prompt, on, notes }, w) {
		const title = on ? [["vault/projects/", "dim"], ["shop.md", "ink b"]] : [["memory", "ink b"], [" · off", "dim"]];
		const body = on ? notes.map((note) => [["- ", "dim"], [note, "ink"]]) : [[["Nothing is kept between sessions.", "dim"]]];
		return [...pane(w, { title }, pad(body, 6)), [], [], ...promptPane(w, prompt)];
	},
};

export const ANSWERS = { role, budget, checks, model, free, memory };
