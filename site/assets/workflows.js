/* The hero stage: a chosen crew persona runs a chosen multi-stage workflow on a real task. */
import { fit, pane, promptPane, split } from "./term.js";

const MODELS = ["claude-sonnet-5-5", "qwen3-coder", "glm-4.6", "deepseek-v3.2", "gpt-5"];

/** Workflow stage hues match brand decisions: orchestrator violet, scout cyan, builder blue, verify/tester mint, reviewer amber, docs rose. */
const STAGE_HUES = [
	["vio", /orchestrat|lead|architect|planner/i],
	["cyan", /scout|research|explor|search/i],
	["warn", /review|critic|audit/i],
	["ok", /verify|test|\bqa\b|check/i],
	["rose", /doc|writer|copy/i],
];
const hueOf = (stage) => STAGE_HUES.find(([, pattern]) => pattern.test(stage))?.[0] ?? "acc";

/** Selectable crew personas (WHO works with you). Switchable mid-session with context kept. */
export const CREWS = {
	systems: { label: "Systems", folder: "~/payments", task: "fix 401 token refresh race" },
	frontend: { label: "Frontend", folder: "~/web-app", task: "prevent stale state flicker on tab switch" },
	security: { label: "Security", folder: "~/auth-svc", task: "audit webhook signature replay path" },
	infra: { label: "Infra", folder: "~/deploy", task: "make retry backoff deterministic in CI" },
};

/** Selectable workflows (HOW the task runs). Each stage owns its model slot and permissions. */
export const WORKFLOWS = {
	build: {
		label: "Build & Check",
		cap: 5,
		models: { orchestrator: MODELS[0], builder: MODELS[1], verify: MODELS[2], reviewer: MODELS[0] },
		steps: [
			[["orchestrator", "planning", "scoped lock + retry", 0.04]],
			[["builder", "editing handler", "patched race path", 0.05]],
			[["verify", "lsp + tests", "1 race test fails", 0.01, "failed"]],
			[["builder", "fixing scope", "updated lock guard", 0.02]],
			[["verify", "re-running suite", "24/24 tests pass", 0.01]],
			[["reviewer", "auditing diff", "clean, ready", 0.05]],
		],
	},
	strict: {
		label: "Deep & Strict",
		cap: 8,
		crossFamily: true,
		models: { orchestrator: MODELS[0], builder: MODELS[1], verify: MODELS[3], reviewer: MODELS[4] },
		steps: [
			[["orchestrator", "deep plan", "mapped edge cases", 0.09]],
			[["builder", "implementing", "isolated worktree", 0.06]],
			[["verify", "lsp + tests", "32/32 tests pass", 0.02]],
			[["reviewer", "cross-family audit", "found 1 replay edge", 0.11, "failed"]],
			[["orchestrator", "re-planning fix", "tightened idempotency", 0.06]],
			[["builder", "applying patch", "added replay guard", 0.03]],
			[["verify", "re-running suite", "34/34 tests pass", 0.01]],
			[["reviewer", "final sign-off", "verified clean", 0.08]],
		],
	},
	solo: {
		label: "Solo",
		cap: 2,
		local: true,
		models: { builder: "qwen2.5-coder:14b" },
		steps: [
			[["builder", "reading files", "located root cause", 0]],
			[["builder", "editing code", "minimal patch", 0]],
			[["builder", "running tests", "12/12 tests pass", 0]],
		],
	},
};

const KINDS = [
	["orchestrator", /orchestrat|lead|architect|planner/i],
	["scout", /scout|research|explor|search/i],
	["reviewer", /review|critic|audit/i],
	["verify", /verify|test|\bqa\b|check/i],
];
const kindOf = (name) => KINDS.find(([, pattern]) => pattern.test(name))?.[0] ?? "builder";

/** Builds a custom workflow from comma-separated stage names a visitor entered. */
export const workflowOf = (names) => {
	const clean = names.map((name, i) => {
		const before = names.slice(0, i).filter((other) => other === name).length;
		return before ? `${name} ${before + 1}` : name;
	});
	const byKind = (kind) => clean.filter((name) => kindOf(name) === kind);
	const steps = [];
	if (clean.length === 1) {
		const [only] = clean;
		steps.push([[only, "reading code", "mapped files", 0.02]], [[only, "applying fix", "patch ready", 0.04]], [[only, "checking", "all pass", 0.01]]);
	} else {
		const [lead = "orchestrator", ...restLeads] = byKind("orchestrator");
		const builders = [...restLeads, ...byKind("builder")];
		const writers = builders.length ? builders : [lead];
		const [firstCheck, ...moreChecks] = byKind("verify");
		steps.push([[lead, "planning", "scoped plan", 0.04]]);
		if (byKind("scout").length) steps.push(byKind("scout").map((name) => [name, "reading code", "mapped callers", 0.01]));
		steps.push(writers.map((name) => [name, "editing", "patch written", 0.05]));
		if (firstCheck) {
			steps.push([[firstCheck, "lsp + tests", "1 check failed", 0.01, "failed"], ...moreChecks.map((name) => [name, "checking", "clean", 0.01])]);
			steps.push([[writers.at(-1), "fixing", "issue resolved", 0.02]], [[firstCheck, "re-running", "all green", 0.01]]);
		}
		if (byKind("reviewer").length) steps.push(byKind("reviewer").map((name) => [name, "reviewing diff", "verified clean", 0.06]));
	}
	const work = steps.filter((step) => step.length);
	const order = [...new Set(work.flat().map(([name]) => name))];
	return {
		label: "Custom",
		cap: 5,
		models: Object.fromEntries(order.map((name, i) => [name, MODELS[i % MODELS.length]])),
		steps: work,
	};
};

const MARKS = { done: ["✓", "ok"], failed: ["✗", "err"] };

const row = ({ stage, model, state, note }, w, spin) => {
	const name = Math.min(14, Math.floor(w * 0.3));
	const left = [["● ", hueOf(stage)], ...fit([[stage, "ink b"]], name), [" ", ""]];
	const right = [MARKS[state] ?? [spin, "acc"], [" ", ""], [note, state === "busy" ? "dim" : "ink"]];
	return w < 52 ? [...left, ...right] : [...left, ...fit([[model, "dim"]], 19), ...right];
};

const ROWS = 4;

export const workflowScene = {
	rows: 14,
	rest: 3200,
	loop: false,
	start: ({ crew = CREWS.systems, workflow = WORKFLOWS.build }) => ({ crew, workflow, stages: [], task: "", prompt: "", spent: 0, ask: false, end: false }),
	async script(state, io) {
		const { crew, workflow } = state;
		const put = (stage, patch) => {
			const known = state.stages.some((entry) => entry.stage === stage);
			const stages = known ? state.stages : [...state.stages, { stage, model: workflow.models[stage] }];
			io.set({ stages: stages.map((entry) => (entry.stage === stage ? { ...entry, ...patch } : entry)) });
		};
		await io.wait(360);
		await io.type("prompt", crew.task);
		await io.wait(280);
		io.set({ task: crew.task, prompt: "" });
		for (const step of workflow.steps) {
			for (const [stage, doing] of step) {
				put(stage, { state: "busy", note: doing });
				await io.wait(Math.min(180, 700 / step.length));
			}
			await io.wait(920);
			for (const [stage, , did, cost, result = "done"] of step) {
				put(stage, { state: result, note: did });
				io.set({ spent: state.spent + cost });
				await io.wait(Math.min(200, 700 / step.length));
			}
			await io.wait(280);
		}
		io.set({ ask: true });
		await io.wait(2000);
		io.set({ ask: false, end: true });
	},
	view({ crew, workflow, stages, task, prompt, spent, ask, end }, w, spin) {
		const list = stages.map((entry) => row(entry, w - 4, spin)).slice(-ROWS);
		while (list.length < ROWS) list.push([]);
		const meter = workflow.local ? [["local · offline", "ok"]] : [[`$${spent.toFixed(2)}`, "ink"], [` / $${workflow.cap.toFixed(2)} cap`, "dim"]];
		const badge = workflow.crossFamily ? [[" · cross-family review", "warn"]] : [];
		const title = [["workflow · ", "dim"], [workflow.label, "ink b"], ...badge];
		const body = [
			split([["crew  ", "dim"], [crew.label, "ink b"], ["  ·  ", "line"], [crew.folder, "dim"]], [[workflow.local ? "local" : "Build", "acc"]], w),
			...pane(w, { title, keys: meter }, list),
			task ? [["  you  ", "ink b"], [task, "ink"]] : [],
		];
		if (ask) {
			body.push(...pane(w, { title: [["needs you", "acc b"]], style: "acc" }, [[[" y keep diff ", "acc r"], ["  [", "line"], ["d", "ink b"], [" diff", "ink"], ["]  [", "line"], ["n", "ink b"], [" rewind", "ink"], ["]", "line"]]]));
		} else {
			body.push([], end ? [["  ✓ ", "ok"], ["kept. ", "ink"], ["Rewind anytime to undo this turn.", "dim"]] : [], []);
		}
		return [...body, ...promptPane(w, prompt)];
	},
};
