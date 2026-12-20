// What public text must never contain. Shared by check-public-text.mjs (PR and commit text)
// and check-repo.mjs (tracked files), so the two never drift apart.

/** Rules for public text. `files: true` rules also apply to every tracked text file (check-repo.mjs). */
export const RULES = [
	{
		rule: "session-link",
		files: true,
		re: /\b(claude\.ai\/(code|chat|share|artifact|project)s?\b|chatgpt\.com\/(share|c|g)\/|chat\.openai\.com|gemini\.google\.com\/(app|share)|g\.co\/gemini\/share|chat\.deepseek\.com|kimi\.(ai|moonshot\.cn)\/(chat|share)|chat\.qwen\.ai|opncd\.ai\/s\/|opencode\.ai\/s\/|poe\.com\/s\/|perplexity\.ai\/search)/i,
		why: "links to agent sessions, chats and artifacts are private",
	},
	{
		rule: "session-trailer",
		re: /^[\w-]*(session|transcript|conversation|chat|prompt)[\w-]*:\s*(https?:\/\/|[\w-]{16,}\s*$)/i,
		why: "session, chat and prompt trailers are private",
	},
	{
		rule: "tool-credit",
		re: /^(co-authored-by|author):.*\b(claude|anthropic|openai|chatgpt|gpt|copilot|gemini|deepseek|qwen|kimi|moonshot|glm|zhipu|mistral|cursor|devin|codex|opencode|hermes|aider|windsurf|cline)\b/i,
		why: "the person who opens the PR is the author; no co-author lines for tools",
	},
	{
		rule: "tool-footer",
		files: true,
		re: /\b(generated|written|created|made) (with|by|using) \[?(an? )?(ai|llm|claude|chatgpt|gpt|copilot|gemini|deepseek|qwen|kimi|glm|cursor|devin|codex|opencode|hermes|aider)\b/i,
		why: "no notes about which tool or model wrote this",
	},
	{
		rule: "model-meta",
		files: true,
		re: /<meta\s+name=["']?(claude|anthropic|openai|gemini):/i,
		why: "artifact metadata does not belong in public HTML",
	},
	{
		rule: "model-markup",
		files: true,
		re: /<\/?(thinking|reasoning|scratchpad|analysis|reflection)>|\bas an ai\b|\bi('m| am) an ai\b/i,
		why: "model reasoning does not belong in public text",
	},
	{
		rule: "narration",
		re: /^(let me|now (let me|i('ll| will))|i('ll| will) now|great[,!] (now|let)|perfect[,!] (now|let)|okay[,!] (now|let)|you'?re (absolutely )?right|i apologi[sz]e|here'?s (the|an?) (updated|revised|final))\b/i,
		why: "describe the change for a reader, do not narrate the session",
	},
	{
		rule: "local-path",
		files: true,
		re: /(\/Users\/|\/home\/)(?!(user|you|me|name|runner|example|<[^>]+>)\/)[\w.-]+\/|\b[A-Z]:\\Users\\(?!(user|you|name|example)\\)/,
		why: "local paths reveal a contributor's machine",
	},
	{
		rule: "emoji",
		re: /\p{Extended_Pictographic}/u,
		why: "no emojis in commits or PR text",
	},
];
