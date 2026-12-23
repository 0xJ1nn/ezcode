import assert from "node:assert/strict";
import { test } from "node:test";
import { pathToFileURL } from "node:url";

const load = (file) => import(pathToFileURL(`${process.cwd()}/src/${file}`));

test("no unit reaches the next one", async () => {
	const { formatDuration } = await load("duration.js");
	const cases = [
		[0, "0s"],
		[45.4, "45s"],
		[59.5, "1m 0s"],
		[60, "1m 0s"],
		[119.7, "2m 0s"],
		[725, "12m 5s"],
		[3599.6, "1h 0m"],
		[3600, "1h 0m"],
		[7185, "2h 0m"],
		[7199.6, "2h 0m"],
		[12000, "3h 20m"],
	];
	for (const [seconds, text] of cases) assert.equal(formatDuration(seconds), text, String(seconds));
});

test("the report still adds up", async () => {
	const { weeklyReport } = await load("report.js");
	const report = weeklyReport([
		{ person: "Ada", seconds: 59.7 },
		{ person: "Lin", seconds: 7190 },
	]);
	assert.equal(report, "Lin: 2h 0m\nAda: 1m 0s\ntotal: 2h 1m");
});
