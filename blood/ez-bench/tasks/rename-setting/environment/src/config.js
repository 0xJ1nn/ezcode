import { readFileSync } from "node:fs";

const DEFAULTS = { feeds: [], retries: 2, timeoutMs: 5000 };

/** Reads a configuration file. Settings nobody knows are passed over with a warning. */
export function loadConfig(path) {
	const read = JSON.parse(readFileSync(path, "utf8"));
	const warnings = Object.keys(read)
		.filter((key) => !(key in DEFAULTS))
		.map((key) => `unknown setting ${key}`);
	const config = { ...DEFAULTS };
	for (const key of Object.keys(DEFAULTS)) {
		if (key in read) config[key] = read[key];
	}
	if (!(config.timeoutMs > 0)) throw new Error("timeoutMs has to be more than 0");
	return { ...config, warnings };
}
