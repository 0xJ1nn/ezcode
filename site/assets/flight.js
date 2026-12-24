// The landing page's flight: one stop per section. x and y are in half screen heights at the ship's distance.
const wide = (a) => [
	{ planet: [a * 4.3, -4.9, -9, 4.7], ships: [[a * 1.3, 0.62, -4.2, 0.98]], shade: 0.5 },
	{ planet: [a * 7, -9, -9, 3], ships: [[a * 1.5, 1.5, -4.2, 0.55]], nose: [0.86, 0.3, -0.36], warp: 1, shade: 0 },
	{ planet: [a * 5.6, -5.4, -9, 4.2], ships: [[a * 2.6, 1.9, -4.2, 0.95]], shade: 0 },
	{ planet: [a * 5.4, 4.4, -11, 3.4], shade: 0 },
	{ planet: [-a * 4.4, 5.4, -12, 4.4], ships: [[a * 1.5, 1.5, -5, 0.5], [a * 1.0, 1.7, -4.7, 0.5], [a * 1.8, 1.1, -5.4, 0.5], [a * 0.55, 1.6, -5, 0.5]], shade: 0 },
	{ planet: [a * 3.2, -9.4, -9, 8.4], ships: [[a * 1.25, 0.7, -5, 0.62]], nose: [0.9, 0.18, 0.05], shade: 0 },
	{ planet: [a * 4.4, 4.0, -9, 3.0], ships: [[-a * 1.2, -1.9, -6, 0.4]], nose: [0.82, 0.5, -0.38], shade: 0 },
	{ planet: [a * 5.4, -5.4, -11, 3.4], cool: 1, shade: 0 },
	{ planet: [-a * 4.4, -7.0, -11, 5], ships: [[a * 1.5, 0.6, -4.6, 0.84], [a * 1.02, 0.4, -5.2, 0.66], [a * 1.5, -0.7, -5.2, 0.66]], cool: 1, shade: 0 },
	{ planet: [-a * 3.2, -0.4, -9, 3.6], ships: [[-a * 0.5, 1.7, -5.4, 0.55]], nose: [-0.86, -0.3, -0.2], cool: 1, shade: 0 },
	{ planet: [a * 5.4, -5.4, -11, 3.4], cool: 1, shade: 0 },
	{ planet: [a * 5.4, 4.4, -11, 3.4], shade: 0 },
	{ planet: [0, -11.6, -9, 9.0], ships: [[0.2, 1.75, -5, 0.5]], nose: [0.62, 0.72, -0.1], shade: 0 },
];

const tall = () => [
	{ planet: [2.2, 4.87, -9, 2.7], ships: [[0.5, 1.72, -4.2, 0.33]], shade: 0.7 },
	{ planet: [9, 9, -10, 2.7], ships: [[0.4, 2.2, -4.6, 0.3]], nose: [0.86, 0.3, -0.36], warp: 1, shade: 0 },
	{ planet: [2.6, 5, -10, 2.8], shade: 0 },
	{ planet: [3, 5.6, -12, 2.6], shade: 0 },
	{ planet: [-3, 6, -10, 2.7], ships: [[0.4, 2.15, -5, 0.3], [-0.35, 1.9, -5, 0.3], [0.65, 1.6, -5, 0.3], [-0.05, 1.4, -5, 0.3]], shade: 0 },
	{ planet: [1.0, 3.2, -9, 2.5], ships: [[-0.1, 1.55, -5, 0.4]], nose: [0.9, 0.18, 0.05], shade: 0 },
	{ planet: [1.9, 4.6, -9, 2.4], shade: 0 },
	{ planet: [2.4, 5.0, -12, 2.8], cool: 1, shade: 0 },
	{ planet: [-3.0, 5.0, -11, 2.8], ships: [[0.42, 1.65, -4.8, 0.42], [-0.4, 1.5, -5.2, 0.32], [0.4, 0.85, -5.2, 0.32]], cool: 1, shade: 0 },
	{ planet: [-0.5, 3.4, -9, 2.4], ships: [[0.5, 2.2, -6, 0.32]], nose: [-0.8, -0.3, -0.3], cool: 1, shade: 0 },
	{ planet: [2.4, 5.0, -12, 2.8], cool: 1, shade: 0 },
	{ planet: [3, 5.6, -12, 2.6], shade: 0 },
	{ planet: [0, -9.4, -9, 6.6], ships: [[0, 1.3, -5, 0.46]], nose: [0.5, 0.8, -0.1], shade: 0 },
];

export const flight = (aspect) => (aspect > 1.05 ? wide(aspect) : tall());

/** The material each stop is shown in until the visitor clicks the sky. */
export const LOOKS = ["liquid", "particles", "liquid", "ascii", "liquid", "liquid", "led", "ascii", "halftone", "liquid", "ascii", "ascii", "liquid"];
