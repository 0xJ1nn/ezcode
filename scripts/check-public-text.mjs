// Checks text that becomes part of the public history: PR titles, PR bodies and commit messages.
// Usage: node scripts/check-public-text.mjs <title|body|commit|commits> < text
//   commits reads several messages separated by NUL bytes, each optionally led by an
//   "Author: name <email>" line (git log --format='Author: %an <%ae>%n%n%B%x00').
// Exit code 1 when the text breaks a rule in AGENTS.md, "Public text".
import { RULES } from "./public-text-rules.mjs";

const TITLE = /^(feat|fix|perf|refactor|test|docs|build|ci|chore)\([a-z0-9-]+\)!?: \S.{0,70}$/;
const BODY_HEADINGS = ["### What changed", "### How I verified it"];

const scan = (label, text) =>
	text.split("\n").flatMap((line, index) =>
		RULES.filter(({ re }) => re.test(line)).map(({ rule, why }) => `${label}:${index + 1}  ${rule}  ${why}  "${line.trim().slice(0, 80)}"`),
	);

const checks = {
	title: (text) => {
		const title = text.trim();
		const problems = scan("title", title);
		if (!TITLE.test(title)) problems.push(`title  format  use "type(scope): summary" in at most 80 characters, for example "fix(tui): keep prompt focus after resize"`);
		return problems;
	},
	body: (text) => {
		const problems = scan("body", text);
		for (const heading of BODY_HEADINGS) {
			const start = text.indexOf(heading);
			const rest = start === -1 ? "" : text.slice(start + heading.length).split(/\n#{1,3} /)[0];
			const filled = rest.replace(/<!--[\s\S]*?-->/g, "").trim();
			if (!filled) problems.push(`body  template  fill in "${heading}" from the pull request template`);
		}
		return problems;
	},
	commit: (text) => scan("commit", text),
	commits: (text) =>
		text
			.split("\0")
			.map((message) => message.trim())
			.filter(Boolean)
			.flatMap((message) => scan(`commit "${message.split("\n")[0].slice(0, 50)}"`, message)),
};

const kind = process.argv[2] ?? "";
const check = checks[kind];
if (!check) {
	console.error("usage: node scripts/check-public-text.mjs <title|body|commit|commits> < text");
	process.exit(2);
}

const chunks = [];
for await (const chunk of process.stdin) chunks.push(chunk);
const problems = check(Buffer.concat(chunks).toString("utf8"));

if (problems.length > 0) {
	console.error(problems.join("\n"));
	console.error(`\n${problems.length} problem${problems.length === 1 ? "" : "s"}. Public text is finished prose for a reader; see AGENTS.md, "Public text".`);
	process.exit(1);
}
console.log(`check-public-text: ${kind} clean`);
