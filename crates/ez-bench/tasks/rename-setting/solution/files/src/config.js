import { readFileSync } from "node:fs";

const DEFAULTS = { feeds: [], retries: 2, timeout: 5 };

/** Reads a configuration file. Settings nobody knows are passed over with a warning. */
export function loadConfig(path) {
	const { timeoutMs, ...read } = JSON.parse(readFileSync(path, "utf8"));
	const warnings = Object.keys(read)
		.filter((key) => !(key in DEFAULTS))
		.map((key) => `unknown setting ${key}`);
	if (timeoutMs !== undefined) {
		warnings.push("timeoutMs is deprecated, use timeout in seconds");
		read.timeout ??= timeoutMs / 1000;
	}
	const config = { ...DEFAULTS };
	for (const key of Object.keys(DEFAULTS)) {
		if (key in read) config[key] = read[key];
	}
	if (!(config.timeout > 0)) throw new Error("timeout has to be more than 0");
	return { ...config, warnings };
}
