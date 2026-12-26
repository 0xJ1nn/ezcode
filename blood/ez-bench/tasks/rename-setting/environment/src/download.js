import { request } from "./request.js";

/** Downloads every feed. A feed that fails is tried again, each time with twice the waiting time. */
export async function downloadAll(config, send = request) {
	const texts = [];
	for (const url of config.feeds) texts.push(await download(url, config, send));
	return texts;
}

async function download(url, { retries, timeoutMs }, send) {
	for (let attempt = 0; ; attempt++) {
		try {
			return await send(url, { timeoutMs: timeoutMs * 2 ** attempt });
		} catch (error) {
			if (attempt >= retries) throw error;
		}
	}
}
