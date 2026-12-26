import { formatDuration } from "./duration.js";

/** One line per person, the longest time first, and the total at the end. */
export function weeklyReport(entries) {
	const totals = new Map();
	for (const { person, seconds } of entries) {
		totals.set(person, (totals.get(person) ?? 0) + seconds);
	}
	const rows = [...totals].sort((a, b) => b[1] - a[1]);
	const lines = rows.map(([person, seconds]) => `${person}: ${formatDuration(seconds)}`);
	const all = rows.reduce((sum, [, seconds]) => sum + seconds, 0);
	return [...lines, `total: ${formatDuration(all)}`].join("\n");
}
