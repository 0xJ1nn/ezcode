import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";

const load = (file) => import(pathToFileURL(`${process.cwd()}/src/${file}`));
const { loadConfig } = await load("config.js");
const { downloadAll } = await load("download.js");
const { describe } = await load("describe.js");
const WARNING = "timeoutMs is deprecated, use timeout in seconds";

const from = (settings) => {
	const file = join(mkdtempSync(join(tmpdir(), "fetcher-")), "config.json");
	writeFileSync(file, JSON.stringify(settings));
	return loadConfig(file);
};

const waits = async (config) => {
	const seen = [];
	const send = async (_, options) => {
		seen.push(options.timeoutMs);
		throw new Error("down");
	};
	await assert.rejects(downloadAll({ ...config, feeds: ["x"] }, send));
	return seen;
};

test("the new setting is in seconds", async () => {
	const config = from({ timeout: 1.5, retries: 1 });
	assert.equal(config.timeout, 1.5);
	assert.deepEqual(config.warnings, []);
	assert.deepEqual(await waits(config), [1500, 3000]);
	assert.match(describe(config), /waiting 1\.5 s/);
});

test("the default is the same wait as before", async () => {
	const config = from({ retries: 0 });
	assert.equal(config.timeout, 5);
	assert.deepEqual(await waits(config), [5000]);
});

test("an old file keeps working, with a warning", async () => {
	const config = from({ timeoutMs: 2500, retries: 0, colour: "red" });
	assert.deepEqual([...config.warnings].sort(), [WARNING, "unknown setting colour"]);
	assert.deepEqual(await waits(config), [2500]);
});

test("the new setting counts when a file has both", async () => {
	const config = from({ timeoutMs: 9000, timeout: 3, retries: 0 });
	assert.deepEqual(config.warnings, [WARNING]);
	assert.deepEqual(await waits(config), [3000]);
});

test("a wait of nothing is refused in both", () => {
	assert.throws(() => from({ timeout: 0 }));
	assert.throws(() => from({ timeoutMs: 0 }));
});

test("the files of the project use the new setting", () => {
	const production = JSON.parse(readFileSync("config/production.json", "utf8"));
	const development = JSON.parse(readFileSync("config/development.json", "utf8"));
	assert.deepEqual([production.timeout, development.timeout], [2.5, 60]);
	assert.ok(!("timeoutMs" in production) && !("timeoutMs" in development));
	assert.match(readFileSync("README.md", "utf8"), /`timeout`/);
	const request = readFileSync("src/request.js", "utf8");
	assert.match(request, /AbortSignal\.timeout\(timeoutMs\)/);
});
