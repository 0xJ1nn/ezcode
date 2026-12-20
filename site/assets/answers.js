/* The six questions, each answered by a short scene. */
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
		await io.type("next", "I have the whole conversation. Writing the first of the two tests.");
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

/** Change the plan before it runs. */
const plan = {
	rows: 11,
	start: () => ({ steps: ["add the export button", "write the CSV file", "email it to every admin", "test a large export"], at: 0, typing: "", editing: false, go: false, done: 0 }),
	async script(state, io) {
		await io.wait(700);
		for (const at of [1, 2]) {
			io.set({ at });
			await io.wait(420);
		}
		io.set({ editing: true });
		await io.type("typing", "let the person download it");
		await io.wait(350);
		io.set({ editing: false, steps: state.steps.with(2, state.typing), typing: "" });
		await io.wait(700);
		io.set({ go: true });
		for (let done = 1; done <= 4; done++) {
			await io.wait(750);
			io.set({ done });
		}
	},
	view({ steps, at, typing, editing, go, done }, w, spin) {
		const rows = steps.map((step, i) => {
			const here = !go && i === at;
			const mark = !go ? [`${i + 1} `, "dim"] : i < done ? ["✓ ", "ok"] : i === done ? [`${spin} `, "acc"] : ["○ ", "dim"];
			const body = here && editing ? [[typing, "ink"], ["▌", "acc"]] : [[step, here ? "ink b" : "ink"]];
			return [[here ? "› " : "  ", "acc"], mark, ...body];
		});
		const keys = go ? [[done < 4 ? "  working to your plan" : "  done, the way you wrote it", "dim"]] : [["[", "line"], ["e", "ink b"], [" edit", "ink"], ["] [", "line"], ["x", "ink b"], [" drop", "ink"], ["] ", "line"], [" ⏎ start ", "acc r"]];
		const title = [["plan", "ink b"], [go ? " · approved" : " · waiting for you", go ? "dim" : "acc"]];
		return pane(w, { title }, [[], ...rows, [], keys, [], []]);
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
		if (blocked) rows.push([["✗ ", "err"], ["gpt-5 costs money", "ink"]], ...text("Nobody in the crew can use it while Free only is on.", w, "dim"));
		if (picked) rows.push([], [["✓ ", "ok"], ["qwen3-coder", "ink"], ["  free", "ok"]]);
		return [...pad(rows, 8), ...promptPane(w, prompt)];
	},
};

/** Talk to one member while the rest carry on. */
const steer = {
	rows: 13,
	start: () => ({ prompt: "", log: [], done: false }),
	async script(state, io) {
		const post = (who, hue, body) => io.set({ log: [...state.log, [who, hue, body]] });
		await io.wait(600);
		post("builder", "acc", "@tester it is ready to try");
		await io.wait(1300);
		post("tester", "ok", "trying it with 3 old orders");
		await io.wait(700);
		await io.type("prompt", "@tester try a refunded one too");
		await io.wait(350);
		io.set({ prompt: "" });
		post("you", "ink", "@tester try a refunded one too");
		await io.wait(1300);
		post("tester", "ok", "good call, that one breaks");
		await io.wait(1100);
		post("builder", "acc", "fixing it now");
	},
	view({ prompt, log }, w, spin) {
		const member = (name, hue, doing) => [["● ", hue], [name.padEnd(9), "ink b"], [`${spin} `, "acc"], [doing, "dim"]];
		const rows = [member("builder", "acc", "editing"), member("tester", "ok", "testing"), [["── ", "line"], ["channel", "dim"], [` ${"─".repeat(Math.max(2, w - 11))}`, "line"]]];
		for (const [who, hue, body] of log) rows.push([["  ", ""], [who.padEnd(9), hue === "ink" ? "ink b" : hue], [body, "ink"]]);
		return [...pad(rows, 10), ...promptPane(w, prompt)];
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

export const ANSWERS = { model, role, plan, free, steer, memory };
