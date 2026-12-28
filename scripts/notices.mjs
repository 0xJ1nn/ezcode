#!/usr/bin/env node
// Prints the libraries that programs of this workspace contain, with their licenses and notices, for a release.
//   node scripts/notices.mjs ez [another package ...]
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";

const NOTICE = /^(licen[cs]e|copying|copyright|notice|unlicense)/i;

const programs = process.argv.slice(2);
if (!programs.length) {
	console.error("usage: node scripts/notices.mjs <package> ...");
	process.exit(1);
}

const metadata = JSON.parse(
	execFileSync("cargo", ["metadata", "--locked", "--format-version", "1"], { maxBuffer: 2 ** 28 }),
);
const packages = new Map(metadata.packages.map((found) => [found.id, found]));
const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));

// Build scripts and tests are not in a program, so only the normal dependencies count. A macro runs while it is
// built, but some of its code can end up in the program.
const inside = new Set();
const visit = (id) => {
	if (inside.has(id)) return;
	inside.add(id);
	for (const { pkg, dep_kinds } of nodes.get(id).deps) {
		if (dep_kinds.some(({ kind }) => kind === null)) visit(pkg);
	}
};
for (const name of programs) {
	const program = metadata.packages.find((found) => found.name === name && !found.source);
	if (!program) {
		console.error(`notices: this workspace has no package ${name}`);
		process.exit(1);
	}
	visit(program.id);
}

// A library from a Git repository may keep its license at the top of that repository.
function notices({ manifest_path, source }) {
	let folder = dirname(manifest_path);
	for (;;) {
		const files = readdirSync(folder, { withFileTypes: true }).filter((file) => file.isFile() && NOTICE.test(file.name));
		if (files.length) return files.map((file) => readFileSync(join(folder, file.name), "utf8").trim());
		if (!source.startsWith("git+") || existsSync(join(folder, ".git")) || folder === dirname(folder)) return [];
		folder = dirname(folder);
	}
}

const libraries = [...inside].map((id) => packages.get(id)).filter(({ source }) => source);
libraries.sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));

const texts = new Map();
const list = libraries.map((library) => {
	const { name, version, license, repository } = library;
	const numbers = notices(library).map((text) => {
		if (!texts.has(text)) texts.set(text, texts.size + 1);
		return texts.get(text);
	});
	const where = numbers.length ? `notices ${numbers.join(", ")}` : `no notice of its own, see ${repository}`;
	return `- ${name} ${version}: ${license}; ${where}`;
});

console.log(`## Libraries in the program\n\n${list.join("\n")}`);
for (const [text, number] of texts) console.log(`\n### Notice ${number}\n\n${text.replace(/^/gm, "    ")}`);
