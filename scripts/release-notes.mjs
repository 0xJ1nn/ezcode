// Prints the CHANGELOG.md section for a release tag (for example v1.2.3) to stdout.
import { readFileSync } from 'node:fs';

const tag = process.argv[2];
if (!tag) {
  console.error('usage: node scripts/release-notes.mjs <tag>');
  process.exit(1);
}

const heading = `## ${tag.replace(/^v/, '')}`;
const lines = readFileSync(new URL('../CHANGELOG.md', import.meta.url), 'utf8').split('\n');

const start = lines.findIndex((line) => line.trim() === heading);
if (start === -1) {
  console.error(`CHANGELOG.md has no section "${heading}" for tag ${tag}.`);
  process.exit(1);
}

const next = lines.findIndex((line, index) => index > start && line.startsWith('## '));
const body = lines.slice(start + 1, next === -1 ? undefined : next);
process.stdout.write(`${body.join('\n').trim()}\n`);
