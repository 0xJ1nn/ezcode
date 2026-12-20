/* The hero: a crew the visitor picks or names, hired and put to work. */
import { fit, pane, promptPane, split } from "./term.js";

const HUES = ["vio", "acc", "warn", "ok", "rose", "cyan"];
const MODELS = ["claude-sonnet-5-5", "glm-4.6", "deepseek-v3.2", "qwen3-coder", "kimi-k2", "gpt-5"];

/** Example crews. Each member is [role, model, what it does]. */
export const CREWS = {
	shop: {
		folder: "~/shop",
		task: "let people save a cart for later",
		members: [
			["architect", "claude-sonnet-5-5", "planned 3 steps"],
			["builder", "glm-4.6", "wrote saved-carts.ts"],
			["a11y checker", "qwen3-coder", "fixed 2 missing labels"],
		],
		hire: ["penny pincher", "deepseek-v3.2", "cut 2 slow queries"],
	},
	game: {
		folder: "~/moonfall",
		task: "make the jump feel less floaty",
		members: [
			["game feel", "claude-sonnet-5-5", "tuned the gravity"],
			["shader wizard", "gpt-5", "added landing dust"],
		],
		hire: ["bored player", "qwen2.5-coder:14b", "found a stuck wall"],
	},
	data: {
		folder: "~/churn",
		task: "why did signups drop in March?",
		members: [
			["sql", "glm-4.6", "joined 4 tables"],
			["statistician", "claude-sonnet-5-5", "ruled out the holidays"],
			["skeptic", "deepseek-v3.2", "asked for the raw rows"],
		],
		hire: ["explainer", "kimi-k2", "wrote it up in plain words"],
	},
	solo: {
		folder: "~/notes",
		task: "fix the typo in the sync error",
		members: [["just ez", "qwen2.5-coder:14b", "fixed 1 line"]],
	},
};

/** Builds a crew from role names a visitor typed. */
export const crewOf = (names) => {
	const work = ["read the code", "made the change", "checked the change", "ran the tests", "wrote the notes"];
	const members = names.map((name, i) => [name, MODELS[i % MODELS.length], work[i % work.length]]);
	const hire = members.length > 1 ? members.pop() : undefined;
	return { folder: "~/yours", task: "fix the login bug", members, hire };
};

const row = (member, i, w, spin) => {
	const { role, model, state, did } = member;
	const mark = state === "busy" ? [spin, "acc"] : state === "done" ? ["✓", "ok"] : ["○", "dim"];
	const name = Math.min(16, Math.floor(w * 0.34));
	const left = [["● ", HUES[i % HUES.length]], ...fit([[role, "ink b"]], name), [" ", ""]];
	const note = state === "done" ? [did, "ink"] : [state === "busy" ? "working" : "joined", "dim"];
	if (w < 50) return [...left, mark, [" ", ""], note];
	return [...left, ...fit([[model, "dim"]], 19), mark, [" ", ""], note];
};

export const crewScene = {
	rows: 17,
	rest: 3600,
	loop: false,
	start: ({ crew = CREWS.shop }) => ({ crew, members: [], task: "", prompt: "", ask: false, end: false }),
	async script(state, io) {
		const { crew } = state;
		const update = (i, patch) => io.set({ members: state.members.map((m, k) => (k === i ? { ...m, ...patch } : m)) });
		const join = ([role, model, did]) => io.set({ members: [...state.members, { role, model, did, state: "idle" }] });
		await io.wait(500);
		for (const member of crew.members) {
			join(member);
			await io.wait(320);
		}
		await io.wait(400);
		await io.type("prompt", crew.task);
		await io.wait(350);
		io.set({ task: crew.task, prompt: "" });
		for (const i of crew.members.keys()) {
			update(i, { state: "busy" });
			await io.wait(260);
		}
		await io.wait(1100);
		update(0, { state: "done" });
		if (crew.hire) {
			await io.type("prompt", `/hire ${crew.hire[0]}`);
			await io.wait(350);
			io.set({ prompt: "" });
			join(crew.hire);
			await io.wait(500);
			update(crew.members.length, { state: "busy" });
		}
		for (const i of [...state.members.keys()].slice(1)) {
			await io.wait(800);
			update(i, { state: "done" });
		}
		await io.wait(500);
		io.set({ ask: true });
		await io.wait(2000);
		io.set({ ask: false, end: true });
	},
	view({ crew, members, task, prompt, ask, end }, w, spin) {
		const who = crew.members.length > 1 ? "Crew" : "Solo";
		const list = members.map((member, i) => row(member, i, w - 4, spin));
		while (list.length < 5) list.push([]);
		const count = members.length === 1 ? "1 member" : `${members.length} members`;
		const body = [
			split([["›", "acc"], ["ez", "ink b"], [`  ${crew.folder}`, "ink"]], [[who, "ink"], [" · ", "line"], ["Build", "ink"], [" · ", "line"], ["Here ", "ink"]], w),
			...pane(w, { title: [["crew", "ink b"], [` · ${count}`, "dim"]] }, list),
			task ? [["  you  ", "ink b"], [task, "ink"]] : [],
			[],
		];
		if (ask) body.push(...pane(w, { title: [["needs you", "acc b"]], style: "acc" }, [[[" y keep it ", "acc r"], ["  [", "line"], ["d", "ink b"], [" see the diff", "ink"], ["]", "line"], ["  [", "line"], ["n", "ink b"], [" undo", "ink"], ["]", "line"]]]));
		else body.push([], end ? [["  ✓ ", "ok"], ["kept. ", "ink"], ["Every step can still be undone.", "dim"]] : [], []);
		return [...body, [], ...promptPane(w, prompt)];
	},
};
