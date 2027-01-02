// Checks generated release pages, payload budgets, internal links, and XML well-formedness.
// Usage: node site/check-site.mjs
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, extname, join, posix, relative } from "node:path";
import { fileURLToPath } from "node:url";

const SITE = fileURLToPath(new URL(".", import.meta.url));
const BUILD_SCRIPTS = new Set(["build-releases.mjs", "release-markdown.mjs", "check-site.mjs"]);

const BUDGETS = {
	html: 64 * 1024,
	css: 20 * 1024,
	js: 20 * 1024,
	font: 32 * 1024,
	image: 256 * 1024,
	clip: 200 * 1024,
	xml: 96 * 1024,
	total: 2 * 1024 * 1024,
};

const FRAMEWORK_RE = /\b(?:react-dom|__NEXT_DATA__|__NUXT__|svelte\/|vue\/runtime|@angular\/core)\b/;
const ORIGIN = "https://ezcodeoss.dev";

const walk = (dir) => readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
	const full = join(dir, entry.name);
	if (entry.isDirectory()) return walk(full);
	return [full];
});

const categoryOf = (rel) => {
	const ext = extname(rel).toLowerCase();
	if (ext === ".html") return "html";
	if (ext === ".css") return "css";
	if (ext === ".js" || ext === ".mjs") return "js";
	if (ext === ".woff" || ext === ".woff2") return "font";
	if ([".jpg", ".jpeg", ".png", ".webp", ".svg", ".ico"].includes(ext)) return "image";
	if (rel.startsWith("assets/clips/") && ext === ".json") return "clip";
	if (ext === ".xml") return "xml";
	return "other";
};

const errors = [];
const fail = (msg) => errors.push(msg);

// 1. Ensure generated release pages, Atom feed, and sitemap match CHANGELOG.md.
try {
	const out = execFileSync(process.execPath, [join(SITE, "build-releases.mjs"), "--check"], {
		encoding: "utf8",
	});
	console.log(out.trim());
} catch (err) {
	fail((err.stderr || err.message).trim());
}

// 2. Measure every deployed file and check payload budgets.
const allFiles = walk(SITE)
	.map((full) => ({ full, rel: relative(SITE, full).replaceAll("\\", "/"), size: statSync(full).size }))
	.filter((f) => !BUILD_SCRIPTS.has(f.rel))
	.sort((a, b) => b.size - a.size);

const totals = { total: 0 };
console.log("\nSite payload (bytes):");
for (const file of allFiles) {
	const cat = categoryOf(file.rel);
	totals[cat] = (totals[cat] ?? 0) + file.size;
	totals.total += file.size;
	const limit = BUDGETS[cat];
	const mark = limit && file.size > limit ? " OVER" : "";
	console.log(`  ${String(file.size).padStart(8)}  ${cat.padEnd(6)} ${file.rel}${mark}`);
	if (limit && file.size > limit) fail(`budget: ${file.rel} is ${file.size} bytes (limit ${limit})`);
}
console.log(`  ${String(totals.total).padStart(8)}  total  (limit ${BUDGETS.total})`);
if (totals.total > BUDGETS.total) fail(`budget: total site payload is ${totals.total} bytes (limit ${BUDGETS.total})`);

// 3. Collect HTML files, ids, and check internal links + no heavy runtime frameworks.
const htmlFiles = allFiles.filter((f) => f.rel.endsWith(".html"));
const htmlIds = new Map();
const htmlTexts = new Map();

for (const file of htmlFiles) {
	const text = readFileSync(file.full, "utf8");
	htmlTexts.set(file.rel, text);
	const ids = new Set();
	for (const match of text.matchAll(/\bid="([^"]+)"/g)) ids.add(match[1]);
	htmlIds.set(file.rel, ids);
	if (FRAMEWORK_RE.test(text)) fail(`framework: ${file.rel} references a heavy runtime framework`);
}

for (const file of allFiles.filter((f) => f.rel.endsWith(".js"))) {
	if (FRAMEWORK_RE.test(readFileSync(file.full, "utf8"))) {
		fail(`framework: ${file.rel} references a heavy runtime framework`);
	}
}

const resolveTarget = (fromRel, rawPath) => {
	const clean = rawPath.split("?")[0];
	const normalized = clean.startsWith("/")
		? posix.normalize(clean.slice(1))
		: posix.normalize(posix.join(posix.dirname(fromRel), clean));
	if (normalized === "" || normalized === ".") return "index.html";
	if (normalized.endsWith("/")) return `${normalized}index.html`;
	const candidates = [normalized, `${normalized}.html`, `${normalized}/index.html`];
	return candidates.find((c) => existsSync(join(SITE, c))) ?? null;
};

for (const file of htmlFiles) {
	const text = htmlTexts.get(file.rel);
	for (const match of text.matchAll(/\b(?:href|src)="([^"]+)"/g)) {
		const raw = match[1];
		if (/^(?:https?:|mailto:|data:|javascript:|#)/.test(raw)) {
			if (raw.startsWith("#")) {
				const id = raw.slice(1);
				if (id && !htmlIds.get(file.rel)?.has(id)) fail(`link: ${file.rel} has broken fragment #${id}`);
			}
			continue;
		}
		const [pathPart, hashPart] = raw.split("#");
		const target = resolveTarget(file.rel, pathPart);
		if (!target || !existsSync(join(SITE, target))) {
			fail(`link: ${file.rel} -> "${raw}" does not exist`);
			continue;
		}
		if (hashPart && target.endsWith(".html") && !htmlIds.get(target)?.has(hashPart)) {
			fail(`link: ${file.rel} -> "${raw}" missing #${hashPart} in ${target}`);
		}
	}
	for (const match of text.matchAll(/\brel="alternate"[^>]*\bhref="([^"]+)"/g)) {
		const href = match[1];
		if (href.startsWith(`${ORIGIN}/`)) {
			const target = resolveTarget(file.rel, href.slice(ORIGIN.length));
			if (!target || !existsSync(join(SITE, target))) fail(`link: ${file.rel} alternate "${href}" does not exist`);
		}
	}
}

// 4. Validate XML well-formedness for feed.xml and sitemap.xml.
const checkXml = (rel, requiredRoot, requiredTags) => {
	const full = join(SITE, rel);
	if (!existsSync(full)) {
		fail(`xml: missing ${rel}`);
		return;
	}
	const xml = readFileSync(full, "utf8");
	if (!xml.startsWith('<?xml version="1.0" encoding="UTF-8"?>')) {
		fail(`xml: ${rel} missing UTF-8 XML declaration`);
	}
	const body = xml.replace(/^<\?xml[^?]*\?>/, "").replace(/<!--[\s\S]*?-->/g, "");
	const bareAmp = body.match(/&(?!(?:amp|lt|gt|quot|apos|#\d+|#x[0-9a-fA-F]+);)/);
	if (bareAmp) fail(`xml: ${rel} has unescaped "&"`);
	const stack = [];
	const tagRe = /<(\/?)([A-Za-z_][\w:.-]*)((?:\s+[\w:.-]+="[^"]*")*)\s*(\/?)>/g;
	let cursor = 0;
	let root = null;
	for (const match of body.matchAll(tagRe)) {
		const between = body.slice(cursor, match.index);
		if (between.includes("<") || between.includes(">")) {
			fail(`xml: ${rel} has stray angle bracket near "${between.slice(0, 40)}"`);
		}
		cursor = match.index + match[0].length;
		const [, closing, name, , selfClose] = match;
		if (closing) {
			const top = stack.pop();
			if (top !== name) fail(`xml: ${rel} mismatched closing tag </${name}> (expected </${top ?? "none"}>)`);
		} else {
			if (!root) root = name;
			if (!selfClose) stack.push(name);
		}
	}
	if (body.slice(cursor).includes("<")) fail(`xml: ${rel} has unclosed tag at end of file`);
	if (stack.length > 0) fail(`xml: ${rel} unclosed tags: ${stack.join(", ")}`);
	if (root !== requiredRoot) fail(`xml: ${rel} root is <${root}>, expected <${requiredRoot}>`);
	for (const tag of requiredTags) {
		if (!new RegExp(`<${tag}[\\s>]`).test(body)) fail(`xml: ${rel} missing required <${tag}>`);
	}
	console.log(`xml: ${rel} valid (<${root}>)`);
};

console.log("");
checkXml("releases/feed.xml", "feed", ["id", "title", "link", "updated", "entry"]);
checkXml("sitemap.xml", "urlset", ["url", "loc", "lastmod"]);

// Verify sitemap URLs resolve to real site files.
const sitemap = readFileSync(join(SITE, "sitemap.xml"), "utf8");
for (const match of sitemap.matchAll(/<loc>([^<]+)<\/loc>/g)) {
	const loc = match[1];
	if (!loc.startsWith(`${ORIGIN}/`)) continue;
	const target = resolveTarget("index.html", loc.slice(ORIGIN.length));
	if (!target || !existsSync(join(SITE, target))) fail(`sitemap: ${loc} does not resolve to a file`);
}

// 5. Verify llms.txt references /releases/ and /releases/feed.xml.
const llms = readFileSync(join(SITE, "llms.txt"), "utf8");
for (const needed of [`${ORIGIN}/releases/`, `${ORIGIN}/releases/feed.xml`]) {
	if (!llms.includes(needed)) fail(`llms.txt: missing ${needed}`);
}

if (errors.length > 0) {
	console.error(`\ncheck-site failed (${errors.length}):`);
	for (const error of errors) console.error(`  - ${error}`);
	process.exit(1);
}
console.log(`\ncheck-site: ${allFiles.length} deployed files, ${htmlFiles.length} HTML pages clean`);
