/* The hero: a lead takes a real engineering task and calls in the crew the visitor picked or named. */
import { fit, pane, promptPane, split } from "./term.js";

const MODELS = ["claude-sonnet-5-5", "qwen3-coder", "glm-4.6", "deepseek-v3.2", "gpt-5"];

/** Role hues match brand decisions: lead/planner violet, scout cyan, builder blue, tester mint, reviewer amber, docs rose. */
const ROLE_HUES = [
	["vio", /lead|boss|manager|architect|planner/i],
	["cyan", /scout|research|explor|search/i],
	["warn", /review|critic|skeptic|audit/i],
	["ok", /test|\bqa\b|player/i],
	["rose", /doc|writer|copy/i],
];
const hueOf = (role) => ROLE_HUES.find(([, pattern]) => pattern.test(role))?.[0] ?? "acc";

/** Example crews on realistic engineering workflows. */
export const CREWS = {
	auth: {
		folder: "~/payments",
		task: "fix 401 token refresh race",
		models: { lead: MODELS[0], scout: MODELS[1], builder: MODELS[2], tester: MODELS[3], reviewer: MODELS[4] },
		steps: [
			[["lead", "planning", "split lock + retry", 0.04]],
			[["scout", "tracing 401 handler", "found refresh.rs", 0.01]],
			[["builder", "editing refresh.rs", "serialized refresh", 0.05]],
			[["tester", "running auth tests", "1 race test fails", 0.01, "failed"]],
			[["builder", "fixing lock scope", "fixed deadlock", 0.02]],
			[["tester", "re-running suite", "24/24 tests pass", 0.01]],
			[["reviewer", "auditing diff", "clean, no leaks", 0.06]],
		],
	},
	ci: {
		folder: "~/api",
		task: "stabilize flaky retry backoff test in CI",
		models: { lead: MODELS[4], "log scout": MODELS[1], "git scout": MODELS[1], builder: MODELS[0], tester: MODELS[2] },
		steps: [
			[["lead", "planning", "check clock + seed", 0.05]],
			[["log scout", "reading CI logs", "fails on jitter", 0.01], ["git scout", "checking bisect", "started at #412", 0.01]],
			[["builder", "injecting fake clock", "deterministic tests", 0.06]],
			[["tester", "running 50 iterations", "50/50 pass", 0.02]],
		],
	},
	review: {
		folder: "~/checkout",
		task: "audit webhook idempotency diff for edge cases",
		models: { lead: MODELS[0], scout: MODELS[1], reviewer: MODELS[4], builder: MODELS[2], tester: MODELS[3] },
		steps: [
			[["lead", "scoping diff", "3 files touched", 0.03]],
			[["scout", "mapping callers", "found replay path", 0.01]],
			[["reviewer", "checking signatures", "1 missing await", 0.05, "failed"]],
			[["builder", "adding missing await", "patched webhook.rs", 0.02]],
			[["tester", "replaying event id", "double-charge blocked", 0.01]],
		],
	},
	solo: {
		folder: "~/cli",
		task: "fix panic on empty config.jsonc",
		local: true,
		models: { builder: "qwen2.5-coder:14b" },
		steps: [
			[["builder", "reading config.rs", "found unwrap on EOF", 0]],
			[["builder", "handling empty file", "returns default", 0]],
			[["builder", "running config tests", "11/11 pass", 0]],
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
		const kind = kindOf(only);
		if (kind === "scout") steps.push([[only, "reading the code", "mapped the files", 0.01]], [[only, "summarizing", "reported findings", 0.01]]);
		else if (kind === "reviewer") steps.push([[only, "reading the diff", "found 1 edge case", 0.02]], [[only, "checking tests", "missing timeout test", 0.01]]);
		else if (kind === "tester") steps.push([[only, "running the tests", "42 of 42 pass", 0.01]]);
		else steps.push([[only, "reading the code", "found the bug", 0.02]], [[only, "editing", "fixed it", 0.04]], [[only, "running the tests", "all tests pass", 0.01]]);
	} else {
		const [lead = "lead", ...others] = of("lead");
		const builders = [...others, ...of("builder")];
		const writers = builders.length ? builders : [lead];
		const [first, ...testers] = of("tester");
		steps.push([[lead, "planning", "made a plan", 0.04]]);
		steps.push(of("scout").map((name) => [name, "reading the code", "reported back", 0.01]));
		steps.push(writers.map((name) => [name, "doing their part", "part done", 0.04]));
		if (first) {
			steps.push([[first, "running the tests", "1 test fails", 0.01, "failed"], ...testers.map((name) => [name, "running the tests", "no failures", 0.01])]);
			steps.push([[writers.at(-1), "fixing it", "fixed it", 0.02]], [[first, "running them again", "all tests pass", 0.01]]);
		}
		steps.push(of("reviewer").map((name) => [name, "reading the diff", "nothing to add", 0.05]));
	}
	const work = steps.filter((step) => step.length);
	const order = [...new Set(work.flat().map(([name]) => name))];
	return { folder: "~/yours", task: "fix the auth race bug", models: Object.fromEntries(order.map((name, i) => [name, MODELS[i % MODELS.length]])), steps: work };
};

const MARKS = { done: ["✓", "ok"], failed: ["✗", "err"] };

const row = ({ role, model, state, note }, w, spin) => {
	const name = Math.min(16, Math.floor(w * 0.34));
	const left = [["● ", hueOf(role)], ...fit([[role, "ink b"]], name), [" ", ""]];
	const right = [MARKS[state] ?? [spin, "acc"], [" ", ""], [note, state === "busy" ? "dim" : "ink"]];
	return w < 50 ? [...left, ...right] : [...left, ...fit([[model, "dim"]], 19), ...right];
};

const ROWS = 5;

export const crewScene = {
	rows: 17,
	rest: 3600,
	loop: false,
	start: ({ crew = CREWS.auth }) => ({ crew, members: [], task: "", prompt: "", spent: 0, ask: false, end: false }),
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
		const list = members.map((member) => row(member, w - 4, spin)).slice(above, above + ROWS);
		while (list.length < ROWS) list.push([]);
		const more = [above && `↑ ${above}`, below && `↓ ${below}`].filter(Boolean).join("  ");
		const count = members.length ? ` · ${members.length} ${members.length === 1 ? "member" : "members"}` : "";
		const total = crew.steps.flat().reduce((sum, [, , , cost]) => sum + cost, 0);
		const meter = crew.local ? [["local", "ok"]] : [[`$${spent.toFixed(2)}`, "ink"], [` of $${Math.max(1, Math.ceil(total)).toFixed(2)}`, "dim"]];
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
