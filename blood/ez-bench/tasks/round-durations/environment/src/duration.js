const HOUR = 3600;
const MINUTE = 60;

/** Formats seconds: "45s" below a minute, "12m 5s" below an hour, "3h 20m" from there on. */
export function formatDuration(seconds) {
	if (seconds < MINUTE) return `${Math.round(seconds)}s`;
	if (seconds < HOUR) {
		const minutes = Math.floor(seconds / MINUTE);
		return `${minutes}m ${Math.round(seconds % MINUTE)}s`;
	}
	const hours = Math.floor(seconds / HOUR);
	return `${hours}h ${Math.round((seconds % HOUR) / MINUTE)}m`;
}
