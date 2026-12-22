// Points on the surface of each brand form, on a grid, sorted from top to bottom so forms can trade places.

const length = Math.hypot;
const box = (x, y, z, b, r) => {
	const qx = Math.abs(x) - b[0] + r;
	const qy = Math.abs(y) - b[1] + r;
	const qz = Math.abs(z) - b[2] + r;
	return length(Math.max(qx, 0), Math.max(qy, 0), Math.max(qz, 0)) + Math.min(Math.max(qx, qy, qz), 0) - r;
};
const ball = (x, y, z, r) => length(x, y, z) - r;
const ring = (x, y, z, big, small) => length(length(x, z) - big, y) - small;
const nearest = (a, b) => (a < b ? [a, 0] : [b, 1]);
const COS = Math.cos(0.45);
const SIN = Math.sin(0.45);

/** In the order the shaders number them: cube, crew, device, torus, globe. */
const FORMS = [
	(x, y, z) => nearest(box(x + 0.17, y + 0.17, z + 0.17, [0.5, 0.5, 0.5], 0.03), box(x - 0.51, y - 0.51, z - 0.51, [0.17, 0.17, 0.17], 0.02)),
	(x, y, z) => nearest(Math.min(ball(x, y - 0.42, z, 0.3), ball(x + 0.46, y + 0.36, z, 0.3)), ball(x - 0.46, y + 0.36, z, 0.3)),
	(x, y, z) => {
		const qx = Math.abs(x) - 0.3;
		const qy = Math.abs(y) - 0.72;
		const flat = length(Math.max(qx, 0), Math.max(qy, 0)) + Math.min(Math.max(qx, qy), 0) - 0.14;
		const deep = Math.abs(z) - 0.05;
		const body = Math.min(Math.max(flat, deep), 0) + length(Math.max(flat, 0), Math.max(deep, 0)) - 0.01;
		return nearest(body, box(x, y - 0.7, z - 0.06, [0.12, 0.035, 0.015], 0.015));
	},
	(x, y, z) => [ring(x, y, z, 0.6, 0.27), 0],
	(x, y, z) => nearest(ball(x, y, z, 0.6), ring(x * COS + y * SIN, -x * SIN + y * COS, z, 0.9, 0.035)),
];

const REACH = 1.02;

/** Grid points within half a step of the surface. A coarse pass skips the empty space first. */
const shell = (form, step) => {
	const wide = step * 6;
	const found = [];
	for (let X = -REACH; X <= REACH; X += wide)
		for (let Y = -REACH; Y <= REACH; Y += wide)
			for (let Z = -REACH; Z <= REACH; Z += wide) {
				const half = wide / 2;
				if (Math.abs(form(X + half, Y + half, Z + half)[0]) > wide * 0.9) continue;
				for (let a = 0; a < 6; a++)
					for (let b = 0; b < 6; b++)
						for (let c = 0; c < 6; c++) {
							const [x, y, z] = [X + a * step, Y + b * step, Z + c * step];
							const [distance, lit] = form(x, y, z);
							if (Math.abs(distance) < step * 0.5) found.push([x, y, z, lit]);
						}
			}
	return found;
};

/** `count` points of one form, spread evenly over what the grid found. */
const points = (form, count) => {
	const rough = shell(form, 0.06).length;
	const all = shell(form, 0.06 * Math.sqrt(rough / count));
	const picked = Array.from({ length: count }, (_, i) => all[Math.floor((i * all.length) / count)]);
	return picked.sort((a, b) => b[1] - a[1] || a[0] - b[0]);
};

/** Every form in one texture-sized array: `rows` rows of `width` points per form. */
export const packForms = (count) => {
	const width = 256;
	const rows = Math.ceil(count / width);
	const data = new Float32Array(width * rows * FORMS.length * 4);
	FORMS.forEach((form, f) => {
		points(form, count).forEach((point, i) => data.set(point, (f * rows * width + i) * 4));
	});
	return { width, height: rows * FORMS.length, data };
};
