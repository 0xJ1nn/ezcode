// Renders assets/hero.svg: the raised-cube mark as rotating ASCII, one frame per step, looped with CSS.
// Usage: node scripts/hero-svg.mjs
import { writeFileSync } from "node:fs";

const RAMP = " .,:;-=+*x#%@";
const ROWS = 22;
const COLS = 50;
const FRAMES = 40;
const STEP_S = 0.09;
const CELL_W = 9.6;
const CELL_H = 17;
const PAD = 28;
const ZOOM = 0.95;

const box = (x, y, z, b, r) => {
	const qx = Math.abs(x) - b + r;
	const qy = Math.abs(y) - b + r;
	const qz = Math.abs(z) - b + r;
	return Math.hypot(Math.max(qx, 0), Math.max(qy, 0), Math.max(qz, 0)) + Math.min(Math.max(qx, qy, qz), 0) - r;
};

const shape = (x, y, z) => {
	const body = box(x + 0.17, y + 0.17, z + 0.17, 0.5, 0.03);
	const ez = box(x - 0.51, y - 0.51, z - 0.51, 0.17, 0.02);
	return body < ez ? [body, 0] : [ez, 1];
};

const light = [-0.45, 0.62, 0.64];
const lightLen = Math.hypot(...light);
const [lx, ly, lz] = light.map((v) => v / lightLen);

const frame = (angle) => {
	const cy = Math.cos(angle);
	const sy = Math.sin(angle);
	const cx = Math.cos(0.42);
	const sx = Math.sin(0.42);
	const sd = (x, y, z) => {
		const y1 = y * cx - z * sx;
		const z1 = y * sx + z * cx;
		return shape(x * cy + z1 * sy, y1, -x * sy + z1 * cy);
	};
	const rows = [];
	for (let r = 0; r < ROWS; r++) {
		const cells = [];
		for (let c = 0; c < COLS; c++) {
			const px = ((c + 0.5) / COLS * 2 - 1) * ZOOM * (COLS / ROWS) * 0.59;
			const py = -((r + 0.5) / ROWS * 2 - 1) * ZOOM;
			let z = -2.2;
			let hit = null;
			for (let i = 0; i < 48 && z <= 2.2; i++) {
				const d = sd(px, py, z);
				if (d[0] < 0.004) {
					hit = d;
					break;
				}
				z += d[0];
			}
			if (!hit) {
				cells.push([" ", "s"]);
				continue;
			}
			const e = 0.003;
			const nx = sd(px + e, py, z)[0] - sd(px - e, py, z)[0];
			const ny = sd(px, py + e, z)[0] - sd(px, py - e, z)[0];
			const nz = sd(px, py, z + e)[0] - sd(px, py, z - e)[0];
			const lum = Math.max(0, (nx * lx + ny * ly - nz * lz) / (Math.hypot(nx, ny, nz) || 1)) * 0.85 + 0.12;
			const k = Math.min(RAMP.length - 1, Math.max(1, Math.round(lum * (RAMP.length - 1))));
			cells.push([RAMP[k], hit[1] ? "a" : k < 4 ? "d" : "w"]);
		}
		rows.push(cells);
	}
	return rows;
};

const escape = (ch) => (ch === "&" ? "&amp;" : ch === "<" ? "&lt;" : ch);

const line = (cells, y) => {
	let out = "";
	let run = "";
	let cls = null;
	const flush = () => {
		if (run.trim()) out += cls === "w" ? run : `<tspan class="${cls}">${run}</tspan>`;
		else out += run;
		run = "";
	};
	for (const [ch, c] of cells) {
		const k = ch === " " ? cls : c;
		if (k !== cls) {
			flush();
			cls = k;
		}
		run += escape(ch);
	}
	flush();
	return out.trim() ? `<text y="${y}">${out}</text>` : "";
};

const width = Math.round(COLS * CELL_W + PAD * 2);
const height = Math.round(ROWS * CELL_H + PAD * 2);
const duration = (FRAMES * STEP_S).toFixed(2);
const slot = (100 / FRAMES).toFixed(3);

const groups = [];
for (let f = 0; f < FRAMES; f++) {
	const rows = frame((f / FRAMES) * Math.PI * 2 + 0.6);
	const text = rows.map((cells, r) => line(cells, PAD + (r + 1) * CELL_H - 4)).join("");
	groups.push(`<g style="animation-delay:-${(f * STEP_S).toFixed(2)}s">${text}</g>`);
}

const svg = `<svg xmlns="http://www.w3.org/2000/svg" xml:space="preserve" viewBox="0 0 ${width} ${height}" width="${width}" height="${height}" role="img" aria-label="ezCODE: a rotating ASCII cube with a raised corner">
<style>
text{font:15px ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;fill:#f4f4f4;white-space:pre}
.a{fill:#5b8cff}.d{fill:#5e5e64}
g{visibility:hidden;animation:f ${duration}s steps(1) infinite}
@keyframes f{0%{visibility:visible}${slot}%,100%{visibility:hidden}}
@media (prefers-reduced-motion:reduce){g{animation:none}g:first-of-type{visibility:visible}}
</style>
<rect width="${width}" height="${height}" rx="20" fill="#050505"/>
<g transform="translate(${PAD} 0)" style="visibility:visible;animation:none">${groups.join("")}</g>
</svg>
`;

writeFileSync(new URL("../assets/hero.svg", import.meta.url), svg);
console.log(`assets/hero.svg: ${FRAMES} frames, ${(svg.length / 1024).toFixed(0)} KB`);
