// Parses CHANGELOG.md releases and renders their Markdown into safe HTML.
import { execFileSync } from "node:child_process";
import { existsSync } from "node:fs";

// Used when a checkout does not carry release tags.
const TAG_DATES = {
	"0.2.0": "2027-01-02T03:43:21Z",
	"0.1.0": "2026-12-28T15:06:53Z",
};

export const esc = (s) => s
	.replaceAll("&", "&amp;")
	.replaceAll("<", "&lt;")
	.replaceAll(">", "&gt;")
	.replaceAll('"', "&quot;");

const safeHref = (url) => (/^(https?:\/\/|\/)/.test(url) ? url : "");

export const slug = (text) => text
	.toLowerCase()
	.replace(/[^a-z0-9]+/g, "-")
	.replace(/^-|-$/g, "");

export const clipWords = (text, max) => {
	if (text.length <= max) return text;
	const cut = text.slice(0, max - 3);
	const space = cut.lastIndexOf(" ");
	return `${(space > max * 0.6 ? cut.slice(0, space) : cut).trimEnd()}...`;
};

export const stripMd = (text) => text
	.replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
	.replace(/\*\*([^*]+)\*\*/g, "$1")
	.replace(/`([^`]+)`/g, "$1")
	.replace(/\s+\(#[\d–,\s#-]+\)\.?$/u, "")
	.trim();

const formatDate = (iso) => new Intl.DateTimeFormat("en-GB", {
	day: "numeric",
	month: "long",
	year: "numeric",
	timeZone: "UTC",
}).format(new Date(iso));

const inlineHtml = (raw) => {
	const parts = [];
	const token = /`([^`]+)`|\[([^\]]+)\]\(([^)]+)\)|\*\*([^*]+)\*\*/g;
	let last = 0;
	for (const match of raw.matchAll(token)) {
		if (match.index > last) parts.push(esc(raw.slice(last, match.index)));
		if (match[1] !== undefined) {
			parts.push(`<code>${esc(match[1])}</code>`);
		} else if (match[2] !== undefined) {
			const href = safeHref(match[3]);
			const label = esc(match[2]);
			parts.push(href ? `<a href="${esc(href)}">${label}</a>` : label);
		} else if (match[4] !== undefined) {
			parts.push(`<strong>${inlineHtml(match[4])}</strong>`);
		}
		last = match.index + match[0].length;
	}
	if (last < raw.length) parts.push(esc(raw.slice(last)));
	return parts.join("");
};

const renderMarkdown = (markdown) => {
	const out = [];
	const headings = [];
	const highlights = [];
	let para = [];
	let list = [];
	let code = null;
	let lead = "";
	let changes = 0;

	const flushPara = () => {
		if (!para.length) return;
		const text = para.join(" ").trim();
		if (!lead) lead = stripMd(text);
		out.push(`<p>${inlineHtml(text)}</p>`);
		para = [];
	};
	const flushList = () => {
		if (!list.length) return;
		out.push(`<ul>\n${list.map((item) => `<li>${inlineHtml(item)}</li>`).join("\n")}\n</ul>`);
		list = [];
	};

	for (const line of markdown.split("\n")) {
		if (code !== null) {
			if (line.startsWith("```")) {
				out.push(`<pre><code>${esc(code.join("\n"))}</code></pre>`);
				code = null;
			} else {
				code.push(line);
			}
			continue;
		}
		if (line.startsWith("```")) {
			flushPara();
			flushList();
			code = [];
			continue;
		}
		if (line.startsWith("### ")) {
			flushPara();
			flushList();
			const title = line.slice(4).trim();
			const id = slug(title);
			headings.push([id, title]);
			out.push(`<h2 id="${id}">${esc(title)}</h2>`);
			continue;
		}
		if (line.startsWith("- ")) {
			flushPara();
			const item = line.slice(2).trim();
			list.push(item);
			changes += 1;
			if (highlights.length < 4 && (item.startsWith("**") || !markdown.includes("\n### "))) {
				highlights.push(item);
			}
			continue;
		}
		if (line.trim() === "") {
			flushPara();
			continue;
		}
		flushList();
		para.push(line.trim());
	}
	flushPara();
	flushList();
	return { html: out.join("\n"), headings, lead, changes, highlights };
};

const tagIso = (version, headingRest, root) => {
	const explicit = headingRest.match(/\b(\d{4}-\d{2}-\d{2})\b/);
	if (explicit) return `${explicit[1]}T00:00:00Z`;
	if (existsSync(`${root}/.git`)) {
		try {
			const raw = execFileSync(
				"git",
				["log", "-1", "--format=%cI", `refs/tags/v${version}`],
				{ cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] },
			).trim();
			if (raw) return new Date(raw).toISOString().replace(/\.\d{3}Z$/, "Z");
		} catch {
			// Fall back when the tag is absent in a shallow checkout.
		}
	}
	if (TAG_DATES[version]) return TAG_DATES[version];
	throw new Error(`No release date found for v${version}; add a YYYY-MM-DD date in CHANGELOG.md or tag v${version}.`);
};

/** Parses versioned release sections from CHANGELOG.md, skipping Unreleased. */
export const parseReleases = (changelog, root) => {
	const releases = [];
	let current = null;
	for (const line of changelog.split("\n")) {
		const heading = line.match(/^##\s+(.+?)\s*$/);
		if (heading) {
			if (current) releases.push(current);
			const text = heading[1];
			const match = text.toLowerCase() === "unreleased" ? null : text.match(/^v?(\d+\.\d+\.\d+(?:[-+][\w.]+)?)(.*)$/);
			if (!match) {
				current = null;
				continue;
			}
			const version = match[1];
			const iso = tagIso(version, match[2], root);
			current = { version, tag: `v${version}`, iso, date: formatDate(iso), dateIso: iso.slice(0, 10), lines: [] };
			continue;
		}
		if (current) current.lines.push(line);
	}
	if (current) releases.push(current);
	return releases.map((release) => ({
		...release,
		...renderMarkdown(release.lines.join("\n").trim()),
	}));
};
