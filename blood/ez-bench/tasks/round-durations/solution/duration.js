const HOUR = 3600;
const MINUTE = 60;

/** Formats seconds: "45s" below a minute, "12m 5s" below an hour, "3h 20m" from there on. */
export function formatDuration(seconds) {
	const whole = Math.round(seconds);
	if (whole < MINUTE) return `${whole}s`;
	if (whole < HOUR) return `${Math.floor(whole / MINUTE)}m ${whole % MINUTE}s`;
	const minutes = Math.round(seconds / MINUTE);
	return `${Math.floor(minutes / MINUTE)}h ${minutes % MINUTE}m`;
}
