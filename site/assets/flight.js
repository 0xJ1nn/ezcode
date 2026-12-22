// The landing page's flight: one stop per section. x and y are in half screen heights at the ship's distance.
const wide = (a) => [
	{ planet: [a * 3.3, -4.4, -9, 4.5], ships: [[a * 1.02, 0.66, -4.2, 0.95]], shade: 0.5 },
	{ planet: [a * 3.3, -7.2, -9, 4.5], ships: [[a * 2.6, 1.9, -4.2, 0.95]], dim: 0.75, shade: 0 },
	{ planet: [a * 7, -9, -9, 3], ships: [[a * 1.15, 0.42, -4.2, 0.85]], nose: [0.86, 0.3, -0.36], warp: 1, shade: 0.6 },
	{ planet: [a * 4.6, 5.4, -12, 2.2], dim: 0.42, shade: 0.2 },
	{ planet: [a * 0.4, 8.4, -12, 3.4], ships: [[a * 1.5, 1.0, -5, 0.6], [a * 0.95, 0.4, -4.7, 0.6], [a * 1.85, 0.05, -5.4, 0.6], [a * 1.25, -0.65, -5, 0.6]], shade: 0.45 },
	{ planet: [-a * 5.2, -7.0, -11, 5], ships: [[a * 1.55, 0.55, -4.6, 0.78], [a * 0.95, 0.42, -5.2, 0.62], [a * 1.5, -0.62, -5.2, 0.62]], cool: 1, shade: 0.68 },
	{ planet: [a * 2.0, -10.8, -9, 9.0], ships: [[a * 1.15, 0.62, -6, 0.5]], nose: [0.9, 0.18, 0.05], shade: 0.55 },
	{ planet: [a * 3.5, 2.7, -9, 2.3], ships: [[a * 0.95, 0.1, -6, 0.3]], nose: [0.82, 0.5, -0.38], shade: 0.5 },
	{ planet: [-a * 3.75, -0.5, -9, 3.3], ships: [[a * 0.35, 2.25, -6, 0.42]], nose: [-0.86, -0.3, -0.2], cool: 1, shade: -0.6 },
	{ planet: [a * 5.2, -6.6, -12, 2.4], cool: 1, dim: 0.42, shade: 0.2 },
	{ planet: [0, -11.6, -9, 9.0], ships: [[0.2, 1.75, -5, 0.5]], nose: [0.62, 0.72, -0.1], shade: 0 },
];

const tall = () => [
	{ planet: [2.3, 5.4, -10, 2.8], ships: [[0.16, 1.52, -4.2, 0.42]] },
	{ planet: [2.6, 8, -10, 2.8], dim: 0.7, shade: 0 },
	{ planet: [9, 9, -10, 2.7], ships: [[0.62, -1.0, -4.6, 0.3]], nose: [0.86, 0.3, -0.36], warp: 1, dim: 0.75, shade: 0.7 },
	{ planet: [3, 7.6, -12, 2.2], dim: 0.36, shade: 0 },
	{ planet: [-5, 8, -10, 2.7], ships: [[0.4, 1.95, -5, 0.3], [-0.35, 1.6, -5, 0.3], [0.65, 1.3, -5, 0.3], [-0.05, 0.95, -5, 0.3]], dim: 0.8 },
	{ planet: [-3.4, 5.6, -11, 2.6], ships: [[0.42, 1.55, -4.8, 0.42], [-0.4, 1.4, -5.2, 0.32], [0.4, 0.7, -5.2, 0.32]], cool: 1, shade: 0.7 },
	{ planet: [1.0, 3.2, -9, 2.5], ships: [[-0.1, 1.55, -5, 0.4]], nose: [0.9, 0.18, 0.05], shade: 0.8 },
	{ planet: [1.5, 3.6, -9, 1.9], dim: 0.42, shade: 0.4 },
	{ planet: [-0.5, 3.4, -9, 2.1], ships: [[0.5, 2.3, -6, 0.26]], nose: [-0.8, -0.3, -0.3], cool: 1, shade: 0.7 },
	{ planet: [3, 7.6, -12, 2.2], cool: 1, dim: 0.36, shade: 0 },
	{ planet: [0, -9.4, -9, 6.6], ships: [[0, 1.3, -5, 0.46]], nose: [0.5, 0.8, -0.1], shade: 0 },
];

export const flight = (aspect) => (aspect > 1.05 ? wide(aspect) : tall());

/** The material each stop is shown in until the visitor picks one. */
export const LOOKS = ["liquid", "liquid", "particles", "ascii", "liquid", "halftone", "liquid", "led", "liquid", "ascii", "liquid"];
