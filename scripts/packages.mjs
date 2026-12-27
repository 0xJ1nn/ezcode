// Makes the npm packages and the AUR recipe of a release from its archives. docs/releasing.md says how to publish them.
// Usage: node scripts/packages.mjs <folder with the archives and SHA256SUMS> <new folder>
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { chmodSync, cpSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const NAME = "ezcode-cli";
const SYSTEMS = [
	{ archive: "ez-macos-aarch64.tar.gz", os: "darwin", cpu: "arm64", label: "macOS on Apple silicon" },
	{ archive: "ez-macos-x86_64.tar.gz", os: "darwin", cpu: "x64", label: "macOS on Intel" },
	{ archive: "ez-linux-aarch64.tar.gz", os: "linux", cpu: "arm64", label: "Linux on ARM" },
	{ archive: "ez-linux-x86_64.tar.gz", os: "linux", cpu: "x64", label: "Linux on Intel or AMD" },
	{ archive: "ez-windows-x86_64.tar.gz", os: "win32", cpu: "x64", label: "Windows on Intel or AMD" },
];

const fail = (message) => {
	console.error(`packages: ${message}`);
	process.exit(1);
};

const [from, to] = process.argv.slice(2);
if (!from || !to) fail("usage: node scripts/packages.mjs <folder with the archives> <new folder>");
if (process.platform === "win32") fail("Windows does not keep the mark that makes a file a program. Run this on macOS or Linux");
if (existsSync(to)) fail(`${to} is already there`);

const version = readFileSync(join(ROOT, "crates/ez/Cargo.toml"), "utf8").match(/^version = "(.+)"$/m)[1];
const sums = existsSync(join(from, "SHA256SUMS")) ? readFileSync(join(from, "SHA256SUMS"), "utf8") : fail(`${from} has no SHA256SUMS`);
const digests = new Map(sums.trim().split("\n").map((line) => line.split(/\s+\*?/).reverse()));
for (const { archive } of SYSTEMS) {
	if (!existsSync(join(from, archive))) fail(`${from} has no ${archive}`);
	const digest = createHash("sha256").update(readFileSync(join(from, archive))).digest("hex");
	if (digests.get(archive) !== digest) fail(`${archive} does not match SHA256SUMS`);
}

const shared = {
	version,
	license: "MIT",
	homepage: "https://get-ezcode.pages.dev",
	repository: { type: "git", url: "git+https://github.com/0xJ1nn/ezcode.git" },
	bugs: "https://github.com/0xJ1nn/ezcode/issues",
};
const write = (folder, manifest) => writeFileSync(join(folder, "package.json"), `${JSON.stringify(manifest, null, 2)}\n`);
const npm = resolve(to, "npm");
const commands = [];

for (const { archive, os, cpu, label } of SYSTEMS) {
	const system = `${os}-${cpu}`;
	const folder = join(npm, system);
	const program = os === "win32" ? "ez.exe" : "ez";
	mkdirSync(join(folder, "bin"), { recursive: true });
	execFileSync("tar", ["-xzf", resolve(from, archive), "-C", folder, "LICENSE", "third-party.md"]);
	execFileSync("tar", ["-xzf", resolve(from, archive), "-C", join(folder, "bin"), program]);
	chmodSync(join(folder, "bin", program), 0o755);
	writeFileSync(join(folder, "README.md"), `# ${NAME} for ${label}\n\nThis version holds the ez program for ${label}. Run \`npm install -g ${NAME}\` instead, which picks the right one.\n`);
	write(folder, { name: NAME, description: `The ez program of ezCODE for ${label}`, ...shared, version: `${version}-${system}`, os: [os], cpu: [cpu], files: ["bin", "third-party.md"], preferUnplugged: true });
	commands.push(`npm publish --tag ${system} ${folder}`);
}

const main = join(npm, NAME);
mkdirSync(join(main, "bin"), { recursive: true });
cpSync(join(ROOT, "scripts/npm/ez.js"), join(main, "bin/ez.js"));
chmodSync(join(main, "bin/ez.js"), 0o755);
cpSync(join(ROOT, "scripts/npm/README.md"), join(main, "README.md"));
cpSync(join(ROOT, "LICENSE"), join(main, "LICENSE"));
write(main, {
	name: NAME,
	description: "Fast, lightweight AI coding CLI with a full terminal app: a task in every tab, diff review, rewind and steering",
	keywords: ["ai", "cli", "coding-agent", "terminal", "tui", "llm", "rust", "developer-tools"],
	...shared,
	bin: { ez: "bin/ez.js" },
	files: ["bin"],
	engines: { node: ">=18" },
	// npm installs only the version whose "os" and "cpu" fit, in a folder with the name on the left.
	optionalDependencies: Object.fromEntries(SYSTEMS.map(({ os, cpu }) => [`${NAME}-${os}-${cpu}`, `npm:${NAME}@${version}-${os}-${cpu}`])),
});
commands.push(`npm publish ${main}`);

const aur = resolve(to, "aur");
mkdirSync(aur);
const recipe = readFileSync(join(ROOT, "scripts/aur/PKGBUILD"), "utf8")
	.replace("@VERSION@", version)
	.replace("@SHA256_X86_64@", digests.get("ez-linux-x86_64.tar.gz"))
	.replace("@SHA256_AARCH64@", digests.get("ez-linux-aarch64.tar.gz"));
writeFileSync(join(aur, "PKGBUILD"), recipe);

console.log(`ezCODE ${version}. Publish to npm in this order, the version people install last:`);
for (const command of commands) console.log(`  ${command}`);
console.log(`The AUR recipe is in ${aur}.`);
