import assert from "node:assert/strict";
import { test } from "node:test";
import { loadConfig } from "../src/config.js";
import { describe } from "../src/describe.js";

test("describes the production configuration", () => {
	const config = loadConfig(new URL("../config/production.json", import.meta.url));
	assert.equal(describe(config), "2 feeds, 4 retries, waiting 2.5 s for each answer");
	assert.deepEqual(config.warnings, []);
});
