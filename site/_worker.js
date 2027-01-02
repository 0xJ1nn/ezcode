// Answers /api/goal with the sponsorship goal, read from the public sponsor page. Every other path is a plain file.
const PAGE = "https://github.com/sponsors/0xJ1nn";

/** The goal and the public sponsors on a GitHub Sponsors page, or null when the page has no monthly goal. */
const readGoal = (html) => {
	const percent = html.match(/width:\s*([\d.]+)%[^>]*sponsors-goal-progress-bar/)?.[1];
	const target = html.match(/towards\s*<span[^>]*>\s*\$([\d,]+) per month/)?.[1];
	if (!percent || !target) return null;
	const list = html.split('id="sponsors-section-list"')[1]?.split("Past sponsors")[0] ?? "";
	const names = [...list.matchAll(/data-hovercard-url="\/(?:users|orgs)\/([\w-]+)\/hovercard"/g)].map((match) => match[1]);
	return { percent: Number(percent), target: Number(target.replaceAll(",", "")), sponsors: [...new Set(names)] };
};

export default {
	async fetch(request, env, context) {
		const { origin, pathname } = new URL(request.url);
		if (pathname !== "/api/goal") return env.ASSETS.fetch(request);
		const key = `${origin}/api/goal`;
		const kept = await caches.default.match(key);
		if (kept) return kept;
		const page = await fetch(PAGE, { headers: { "User-Agent": "ezcodeoss.dev" } });
		const goal = page.ok ? readGoal(await page.text()) : null;
		if (!goal) return new Response(null, { status: 502, headers: { "Cache-Control": "no-store" } });
		const answer = Response.json(goal, { headers: { "Cache-Control": "public, max-age=60" } });
		context.waitUntil(caches.default.put(key, answer.clone()));
		return answer;
	},
};
