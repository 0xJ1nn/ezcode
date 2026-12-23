import assert from "node:assert/strict";
import { test } from "node:test";
import { weeklyReport } from "../src/report.js";

test("lists people by time and adds a total", () => {
	const report = weeklyReport([
		{ person: "Ada", seconds: 45 },
		{ person: "Lin", seconds: 3600 },
		{ person: "Ada", seconds: 680 },
	]);
	assert.equal(report, "Lin: 1h 0m\nAda: 12m 5s\ntotal: 1h 12m");
});
