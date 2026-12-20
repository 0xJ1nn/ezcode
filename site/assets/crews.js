/* The hero: a lead takes one task and calls in the crew the visitor picked or named, in the order work happens. */
import { fit, pane, promptPane, split } from "./term.js";

const HUES = ["vio", "cyan", "acc", "warn", "rose"];
const MODELS = ["claude-sonnet-5-5", "qwen3-coder", "glm-4.6", "deepseek-v3.2", "gpt-5"];

/** Example crews. A step is [who, while working, when done, cost]; steps in one list run side by side. */
export const CREWS = {
	shop: {
		folder: "~/shop",
		task: "let people save a cart for later",
		models: { lead: MODELS[0], scout: MODELS[1], builder: MODELS[2], tester: MODELS[3], reviewer: MODELS[4] },
		steps: [
			[["lead", "planning", "planned 3 steps", 0.04]],
			[["scout", "reading the code", "found the files", 0]],
			[["builder", "editing", "changed 3 files", 0.05]],
			[["tester", "running the tests", "1 test fails", 0.01, "failed"]],
			[["builder", "fixing it", "fixed it", 0.02]],
			[["tester", "running them again", "all tests pass", 0.01]],
			[["reviewer", "reading the diff", "nothing to add", 0.06]],
		],
	},
	game: {
		folder: "~/moonfall",
		task: "make the jump feel less floaty",
		models: { lead: MODELS[4], "jump scout": MODELS[1], "level scout": MODELS[1], builder: MODELS[0], playtester: MODELS[2] },
		steps: [
			[["lead", "planning", "planned 2 steps", 0.05]],
			[["jump scout", "reading physics", "found the gravity", 0], ["level scout", "reading levels", "found 2 tall walls", 0]],
			[["builder", "editing", "tuned the jump", 0.08]],
			[["playtester", "running level 2", "stuck on a wall", 0.02, "failed"]],
			[["builder", "fixing it", "fixed the wall", 0.03]],
			[["playtester", "running it again", "reached the end", 0.02]],
		],
	},
	data: {
		folder: "~/churn",
		task: "why did signups drop in March?",
		models: { lead: MODELS[0], "sql scout": MODELS[1], "log scout": MODELS[1], writer: MODELS[2], skeptic: MODELS[3] },
		steps: [
			[["lead", "planning", "split it in two", 0.04]],
			[["sql scout", "reading the tables", "drop on 4 March", 0], ["log scout", "reading the logs", "form broke 4 March", 0]],
			[["writer", "writing report.md", "wrote report.md", 0.03]],
			[["skeptic", "checking the sums", "1 total is wrong", 0.01, "failed"]],
			[["writer", "fixing it", "fixed the total", 0.01]],
			[["skeptic", "checking again", "the sums add up", 0.01]],
		],
	},
	solo: {
		folder: "~/notes",
		task: "fix the typo in the sync error",
		models: { builder: "qwen2.5-coder:14b" },
		steps: [
			[["builder", "reading the code", "found the typo", 0]],
			[["builder", "editing", "fixed 1 line", 0]],
			[["builder", "running the tests", "all tests pass", 0]],
		],
	},
};

const KINDS = [
	["lead", /lead|boss|manager|architect|planner/i],
	["scout", /scout|research|explor|search/i],
	["reviewer", /review|critic|skeptic|audit/i],
	["tester", /test|\bqa\b|player/i],
];
const kindOf = (name) => KINDS.find(([, pattern]) => pattern.test(name))?.[0] ?? "builder";

/** Builds a crew of any size from role names a visitor typed, and puts them in the order the work needs. */
export const crewOf = (names) => {
	const typed = names.map((name, i) => {
		const before = names.slice(0, i).filter((other) => other === name).length;
		return before ? `${name} ${before + 1}` : name;
	});
	const of = (kind) => typed.filter((name) => kindOf(name) === kind);
	const steps = [];
	if (typed.length === 1) {
		const [only] = typed;
		steps.push([[only, "reading the code", "found the bug", 0.02]], [[only, "editing", "fixed it", 0.04]], [[only, "running the tests", "all tests pass", 0.01]]);
	} else {
		const [lead = "lead", ...others] = of("lead");
		const builders = [...others, ...of("builder")];
		const writers = builders.length ? builders : [lead];
		const [first, ...testers] = of("tester");
		steps.push([[lead, "planning", "made a plan", 0.04]]);
		steps.push(of("scout").map((name) => [name, "reading the code", "reported back", 0]));
		steps.push(writers.map((name) => [name, "doing their part", "part done", 0.04]));
		if (first) {
			steps.push([[first, "running the tests", "1 test fails", 0.01, "failed"], ...testers.map((name) => [name, "running the tests", "no failures", 0.01])]);
			steps.push([[writers.at(-1), "fixing it", "fixed it", 0.02]], [[first, "running them again", "all tests pass", 0.01]]);
		}
		steps.push(of("reviewer").map((name) => [name, "reading the diff", "nothing to add", 0.05]));
	}
	const work = steps.filter((step) => step.length);
	const order = [...new Set(work.flat().map(([name]) => name))];
	return { folder: "~/yours", task: "fix the login bug", models: Object.fromEntries(order.map((name, i) => [name, MODELS[i % MODELS.length]])), steps: work };
};

const MARKS = { done: ["✓", "ok"], failed: ["✗", "err"] };

const row = ({ role, model, state, note }, i, w, spin) => {
	const name = Math.min(16, Math.floor(w * 0.34));
	const left = [["● ", HUES[i % HUES.length]], ...fit([[role, "ink b"]], name), [" ", ""]];
	const right = [MARKS[state] ?? [spin, "acc"], [" ", ""], [note, state === "busy" ? "dim" : "ink"]];
	return w < 50 ? [...left, ...right] : [...left, ...fit([[model, "dim"]], 19), ...right];
};

/** Rows the crew box shows at once. A longer crew scrolls to whoever is working. */
const ROWS = 5;

export const crewScene = {
	rows: 17,
	rest: 3600,
	loop: false,
	start: ({ crew = CREWS.shop }) => ({ crew, members: [], task: "", prompt: "", spent: 0, ask: false, end: false }),
	async script(state, io) {
		const { crew } = state;
		const pace = (step, ms) => io.wait(Math.min(ms, 900 / step.length));
		const put = (role, patch) => {
			const known = state.members.some((member) => member.role === role);
			const members = known ? state.members : [...state.members, { role, model: crew.models[role] }];
			io.set({ members: members.map((member) => (member.role === role ? { ...member, ...patch } : member)) });
		};
		await io.wait(500);
		await io.type("prompt", crew.task);
		await io.wait(350);
		io.set({ task: crew.task, prompt: "" });
		for (const step of crew.steps) {
			for (const [role, doing] of step) {
				put(role, { state: "busy", note: doing });
				await pace(step, 180);
			}
			await io.wait(1150);
			for (const [role, , did, cost, result = "done"] of step) {
				put(role, { state: result, note: did });
				io.set({ spent: state.spent + cost });
				await pace(step, 220);
			}
			await io.wait(380);
		}
		io.set({ ask: true });
		await io.wait(2200);
		io.set({ ask: false, end: true });
	},
	view({ crew, members, task, prompt, spent, ask, end }, w, spin) {
		const who = Object.keys(crew.models).length > 1 ? "Crew" : "Solo";
		const now = members.findLastIndex((member) => member.state === "busy");
		const above = Math.max(0, (now < 0 ? members.length : now + 1) - ROWS);
		const below = Math.max(0, members.length - above - ROWS);
		const list = members.map((member, i) => row(member, i, w - 4, spin)).slice(above, above + ROWS);
		while (list.length < ROWS) list.push([]);
		const more = [above && `↑ ${above}`, below && `↓ ${below}`].filter(Boolean).join("  ");
		const count = members.length ? ` · ${members.length} ${members.length === 1 ? "member" : "members"}` : "";
		const limit = Math.max(1, Math.ceil(crew.steps.flat().reduce((sum, [, , , cost]) => sum + cost, 0)));
		const meter = [[`$${spent.toFixed(2)}`, "ink"], [` of $${limit.toFixed(2)}`, "dim"]];
		const body = [
			split([["›", "acc"], ["ez", "ink b"], [`  ${crew.folder}`, "ink"]], [[who, "ink"], [" · ", "line"], ["Build", "ink"], [" · ", "line"], ["Here ", "ink"]], w),
			...pane(w, { title: [["crew", "ink b"], [count, "dim"]], foot: more ? [[`${more} more`, "dim"]] : [], keys: meter }, list),
			task ? [["  you  ", "ink b"], [task, "ink"]] : [],
			[],
		];
		if (ask) body.push(...pane(w, { title: [["needs you", "acc b"]], style: "acc" }, [[[" y keep it ", "acc r"], ["  [", "line"], ["d", "ink b"], [" see the diff", "ink"], ["]", "line"], ["  [", "line"], ["n", "ink b"], [" undo", "ink"], ["]", "line"]]]));
		else body.push([], end ? [["  ✓ ", "ok"], ["kept. ", "ink"], ["Every step can still be undone.", "dim"]] : [], []);
		return [...body, [], ...promptPane(w, prompt)];
	},
};
