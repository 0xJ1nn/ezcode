/** Downloads one address. Stops after `timeoutMs` milliseconds. */
export async function request(url, { timeoutMs }) {
	const answer = await fetch(url, { signal: AbortSignal.timeout(timeoutMs) });
	if (!answer.ok) throw new Error(`${url} answered ${answer.status}`);
	return answer.text();
}
