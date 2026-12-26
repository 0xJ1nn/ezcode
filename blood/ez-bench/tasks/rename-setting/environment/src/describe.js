/** The configuration in one sentence, for the log. */
export function describe(config) {
	const wait = (config.timeoutMs / 1000).toFixed(1);
	return `${config.feeds.length} feeds, ${config.retries} retries, waiting ${wait} s for each answer`;
}
