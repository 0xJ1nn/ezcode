#!/usr/bin/env node
// Starts the ez program that npm installed for this system. `scripts/packages.mjs` puts this file in the package.
const { spawn } = require("node:child_process");

const system = `${process.platform}-${process.arch}`;
const name = `ezcode-cli-${system}`;

let program;
try {
	program = require.resolve(`${name}/bin/ez${process.platform === "win32" ? ".exe" : ""}`);
} catch {
	const known = Object.keys(require("../package.json").optionalDependencies);
	console.error(
		known.includes(name)
			? `ez: npm did not install ${name}. Install again without --omit=optional: npm install -g ezcode-cli`
			: `ez: there is no build for ${system}. To build from source, see https://get-ezcode.pages.dev/docs/#install`,
	);
	process.exit(1);
}

const child = spawn(program, process.argv.slice(2), { stdio: "inherit" });
// The terminal sends ctrl+c to ez as well, so only ez decides what it does.
process.on("SIGINT", () => {});
const forward = (signal) => child.kill(signal);
process.on("SIGTERM", forward);
process.on("SIGHUP", forward);

child.on("error", (error) => {
	console.error(`ez: cannot start ${program}: ${error.message}`);
	process.exit(1);
});
child.on("exit", (code, signal) => {
	if (!signal) process.exit(code);
	process.removeAllListeners(signal);
	process.kill(process.pid, signal);
});
