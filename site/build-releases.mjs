// Generates site/releases/ pages, site/releases/feed.xml, and syncs site/sitemap.xml from CHANGELOG.md.
// Usage: node site/build-releases.mjs [--check]
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { clipWords, esc, parseReleases, slug, stripMd } from "./release-markdown.mjs";

const SITE = fileURLToPath(new URL(".", import.meta.url));
const ROOT = fileURLToPath(new URL("..", import.meta.url));
const ORIGIN = "https://ezcodeoss.dev";
const REPO = "https://github.com/0xJ1nn/ezcode";
const ANALYTICS = `<!-- Cloudflare Web Analytics --><script type='module' src='https://static.cloudflareinsights.com/beacon.min.js' data-cf-beacon='{"token": "965454aa48654539b16e8aee5f4bd918"}'></script><!-- End Cloudflare Web Analytics -->`;

const ARTIFACTS = [
	["macOS (Apple silicon)", "ez-macos-aarch64.tar.gz"],
	["macOS (Intel)", "ez-macos-x86_64.tar.gz"],
	["Linux (ARM64, static)", "ez-linux-aarch64.tar.gz"],
	["Linux (x86_64, static)", "ez-linux-x86_64.tar.gz"],
	["Windows (x86_64)", "ez-windows-x86_64.tar.gz"],
];

const pageShell = ({ title, description, canonical, ogTitle, ogDesc, ogType, heading, sub, side, article }) => `<!DOCTYPE html>
<html lang="en" data-look="paper">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<title>${esc(title)}</title>
<meta name="description" content="${esc(description)}">
<link rel="canonical" href="${ORIGIN}${canonical}">
<link rel="alternate" type="application/atom+xml" title="ezCODE Releases" href="${ORIGIN}/releases/feed.xml">
<meta property="og:title" content="${esc(ogTitle)}">
<meta property="og:description" content="${esc(ogDesc)}">
<meta property="og:type" content="${ogType}">
<meta property="og:site_name" content="ezCODE">
<meta property="og:image" content="${ORIGIN}/assets/og.jpg">
<meta property="og:url" content="${ORIGIN}${canonical}">
<meta name="twitter:card" content="summary_large_image">
<meta name="twitter:title" content="${esc(ogTitle)}">
<meta name="twitter:description" content="${esc(ogDesc)}">
<meta name="twitter:image" content="${ORIGIN}/assets/og.jpg">
<meta name="theme-color" content="#FFFFFF">
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<link rel="stylesheet" href="/assets/fonts/fonts.css">
<link rel="stylesheet" href="/assets/base.css">
<link rel="stylesheet" href="/assets/docs.css">
<link rel="stylesheet" href="/assets/releases.css">
</head>
<body>
<a class="skip" href="#main">Skip to content</a>
<header class="top"><div class="wrap">
<a class="home" href="/"><span class="wm" role="img" aria-label="ezCODE home">code<sup>ez</sup></span></a>
<nav aria-label="Main"><a href="/#features">Features</a><a href="/docs/">Docs</a><a class="keep" href="/releases/" aria-current="true">Releases</a><a href="/#faq">FAQ</a><a class="star" href="${REPO}">GitHub</a></nav>
</div></header>

<div class="docs wrap">
<nav id="side" aria-label="Releases">${side}</nav>
<main id="main">
<div class="cover"><div>
<h1>${esc(heading)}</h1>
<p>${esc(sub)}</p>
</div><canvas id="scene" aria-hidden="true"></canvas></div>
<article>
${article}
</article>
</main>
<nav id="toc" aria-label="On this page"></nav>
</div>

<footer class="foot"><div class="wrap">
<span><span class="wm">code<sup>ez</sup></span></span>
<nav aria-label="Footer"><a href="/">Home</a><a href="/docs/">Docs</a><a href="/releases/">Releases</a><a href="/releases/feed.xml">Feed</a><a href="${REPO}/blob/main/docs/roadmap.md">Roadmap</a><a href="https://github.com/sponsors/0xJ1nn">Sponsor</a><a href="${REPO}/issues">Issues</a><a href="${REPO}/blob/main/SECURITY.md">Security</a><a href="${REPO}/blob/main/LICENSE">MIT license</a></nav>
</div></footer>
<script type="module" src="/assets/releases.js"></script>
${ANALYTICS}
</body>
</html>
`;

const sideNav = (releases, activePath) => {
	const items = [
		["/releases/", "All releases"],
		...releases.map((r) => [`/releases/${r.tag}/`, r.tag]),
		["/releases/feed.xml", "Atom feed"],
		[`${REPO}/releases`, "GitHub Releases"],
	];
	return items.map(([href, label]) => (
		`<a href="${href}"${href === activePath ? ' aria-current="page"' : ""}>${esc(label)}</a>`
	)).join("");
};

const downloadTable = (tag) => {
	const base = `${REPO}/releases/download/${tag}`;
	const rows = ARTIFACTS.map(([platform, file]) => (
		`<tr><td>${esc(platform)}</td><td><a href="${base}/${file}">${file}</a></td></tr>`
	)).join("\n");
	return `<section class="rel-dl" id="downloads">
<h2 id="downloads-heading">Downloads</h2>
<p>Prebuilt archives for <code>${esc(tag)}</code> on GitHub Releases, verified with <a href="${base}/SHA256SUMS"><code>SHA256SUMS</code></a>. Or install the latest version with <code>npm install -g ezcode-cli</code> or the <a href="/docs/#install">install scripts</a>.</p>
<div class="scroll"><table>
<thead><tr><th>Platform</th><th>Archive</th></tr></thead>
<tbody>
${rows}
<tr><td>Checksums</td><td><a href="${base}/SHA256SUMS">SHA256SUMS</a></td></tr>
</tbody>
</table></div>
</section>`;
};

const buildIndex = (releases) => {
	const cards = releases.map((r) => {
		const bullets = r.highlights.slice(0, 3).map((item) => (
			`<li>${esc(clipWords(stripMd(item), 180))}</li>`
		)).join("\n");
		return `<li class="rel-card">
<div class="rel-head">
<h2 id="${slug(r.tag)}"><a href="/releases/${r.tag}/">${esc(r.tag)}</a></h2>
<span class="rel-date">${esc(r.date)}</span>
<span class="rel-count">${r.changes} changes</span>
</div>
<p class="rel-lead">${esc(clipWords(r.lead, 260))}</p>
<ul class="rel-high">
${bullets}
</ul>
<div class="rel-links"><a href="/releases/${r.tag}/">Read release notes</a><a href="${REPO}/releases/tag/${r.tag}">Downloads on GitHub</a></div>
</li>`;
	}).join("\n");

	const article = `<div class="rel-meta">
<span>${releases.length} releases</span>
<a href="/releases/feed.xml">Subscribe via Atom feed</a>
<a href="${REPO}/blob/main/CHANGELOG.md">CHANGELOG.md</a>
</div>
<ul class="rel-list">
${cards}
</ul>`;

	return pageShell({
		title: "Releases · ezCODE",
		description: "Release notes, downloads and Atom feed for ezCODE, generated directly from CHANGELOG.md.",
		canonical: "/releases/",
		ogTitle: "Releases · ezCODE",
		ogDesc: "Release notes, downloads and SHA-256 checksums for every ezCODE release.",
		ogType: "website",
		heading: "Releases",
		sub: "Every ezCODE release, its changes, and direct archive downloads.",
		side: sideNav(releases, "/releases/"),
		article,
	});
};

const buildReleasePage = (release, releases) => {
	const prev = releases[releases.indexOf(release) + 1];
	const nextLink = prev
		? `<a class="next" href="/releases/${prev.tag}/"><span>Previous release</span>${esc(prev.tag)}</a>`
		: `<a class="next" href="/releases/"><span>Back</span>All releases</a>`;

	const shortDesc = clipWords(release.lead, 155);
	const article = `<div class="rel-meta">
<span>Released ${esc(release.date)}</span>
<span>${release.changes} changes</span>
<a href="${REPO}/releases/tag/${release.tag}">GitHub Release</a>
<a href="${REPO}/releases/download/${release.tag}/SHA256SUMS">SHA256SUMS</a>
<a href="/releases/feed.xml">Atom feed</a>
</div>
${release.html}
${downloadTable(release.tag)}
${nextLink}`;

	return pageShell({
		title: `ezCODE ${release.tag} · Releases`,
		description: shortDesc,
		canonical: `/releases/${release.tag}/`,
		ogTitle: `ezCODE ${release.tag}`,
		ogDesc: shortDesc,
		ogType: "article",
		heading: release.tag,
		sub: `Released ${release.date}.`,
		side: sideNav(releases, `/releases/${release.tag}/`),
		article,
	});
};

const buildFeed = (releases) => {
	const updated = releases[0]?.iso ?? "2027-01-01T00:00:00Z";
	const entries = releases.map((r) => {
		const url = `${ORIGIN}/releases/${r.tag}/`;
		const body = `${r.html}\n<p>Downloads and checksums: <a href="${REPO}/releases/tag/${r.tag}">GitHub Release ${r.tag}</a> · <a href="${REPO}/releases/download/${r.tag}/SHA256SUMS">SHA256SUMS</a></p>`;
		return `<entry>
<id>${url}</id>
<title>ezCODE ${esc(r.tag)}</title>
<link rel="alternate" type="text/html" href="${url}"/>
<updated>${r.iso}</updated>
<published>${r.iso}</published>
<author><name>ezCODE</name></author>
<summary type="text">${esc(r.lead)}</summary>
<content type="html">${esc(body)}</content>
</entry>`;
	}).join("\n");

	return `<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
<id>${ORIGIN}/releases/feed.xml</id>
<title>ezCODE Releases</title>
<subtitle>Release notes and downloads for ezCODE, an open-source AI coding CLI written in Rust.</subtitle>
<link rel="self" type="application/atom+xml" href="${ORIGIN}/releases/feed.xml"/>
<link rel="alternate" type="text/html" href="${ORIGIN}/releases/"/>
<updated>${updated}</updated>
${entries}
</feed>
`;
};

const syncSitemap = (existing, releases) => {
	const kept = existing
		.split("\n")
		.filter((line) => line.startsWith("<url>") && !line.includes(`${ORIGIN}/releases/`));
	const latest = releases[0]?.dateIso ?? "2027-01-01";
	const releaseUrls = [
		`<url><loc>${ORIGIN}/releases/</loc><lastmod>${latest}</lastmod></url>`,
		...releases.map((r) => `<url><loc>${ORIGIN}/releases/${r.tag}/</loc><lastmod>${r.dateIso}</lastmod></url>`),
	];
	return `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${kept.join("\n")}
${releaseUrls.join("\n")}
</urlset>
`;
};

const check = process.argv.includes("--check");
const releases = parseReleases(readFileSync(join(ROOT, "CHANGELOG.md"), "utf8"), ROOT);
if (releases.length === 0) throw new Error("No versioned releases found in CHANGELOG.md");

const outputs = new Map([
	[join(SITE, "releases/index.html"), buildIndex(releases)],
	[join(SITE, "releases/feed.xml"), buildFeed(releases)],
	[join(SITE, "sitemap.xml"), syncSitemap(readFileSync(join(SITE, "sitemap.xml"), "utf8"), releases)],
]);
for (const release of releases) {
	outputs.set(join(SITE, `releases/${release.tag}/index.html`), buildReleasePage(release, releases));
}

if (check) {
	const stale = [];
	for (const [path, content] of outputs) {
		const rel = path.slice(ROOT.length + 1);
		if (!existsSync(path) || readFileSync(path, "utf8") !== content) stale.push(rel);
	}
	if (stale.length > 0) {
		console.error(`Generated release files are out of date:\n${stale.map((f) => `  ${f}`).join("\n")}`);
		console.error("Run: node site/build-releases.mjs");
		process.exit(1);
	}
	console.log(`build-releases: ${outputs.size} files up to date (${releases.map((r) => r.tag).join(", ")})`);
} else {
	for (const [path, content] of outputs) {
		mkdirSync(dirname(path), { recursive: true });
		writeFileSync(path, content, "utf8");
	}
	console.log(`build-releases: wrote ${outputs.size} files (${releases.map((r) => r.tag).join(", ")})`);
}
