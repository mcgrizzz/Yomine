#!/usr/bin/env node
// Every check, in one command. CI runs the same file, one part per job.
//
//   node scripts/check.mjs               everything
//   node scripts/check.mjs ui repo       only those parts: engine, app, ui, repo

import { spawn } from 'node:child_process';
import { existsSync, mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const UI = join(ROOT, 'src-tauri/ui');
const PARTS = ['engine', 'app', 'ui', 'repo'];

const asked = process.argv.slice(2);
const unknown = asked.filter((part) => !PARTS.includes(part));
if (unknown.length > 0) fail(`Unknown part: ${unknown.join(', ')}. The parts are ${PARTS.join(', ')}.`);
const parts = asked.length > 0 ? asked : PARTS;
const wants = (part) => parts.includes(part);
const rust = wants('engine') || wants('app');

function fail(message) {
	console.error(message);
	process.exit(1);
}

function run(command, args, { cwd = ROOT, env = {} } = {}) {
	return new Promise((resolve) => {
		const child = spawn(command, args, {
			cwd,
			env: { ...process.env, ...env },
			stdio: ['ignore', 'pipe', 'pipe']
		});
		let output = '';
		child.stdout.on('data', (data) => (output += data));
		child.stderr.on('data', (data) => (output += data));
		child.on('error', (error) => resolve({ ok: false, output: String(error) }));
		child.on('close', (code) => resolve({ ok: code === 0, output }));
	});
}

async function require(command, args, install) {
	const { ok } = await run(command, args);
	if (!ok) fail(`\`${[command, ...args].join(' ')}\` doesn't work. Install it: ${install}`);
}

let failed = false;

/** Runs one check and prints its output only if it fails. `problem` looks for a failure the
 * exit code doesn't show, such as a run in which no test ran. */
async function check(name, command, args, { problem = () => null, ...options } = {}) {
	const start = performance.now();
	const { ok, output } = await run(command, args, options);
	const wrong = ok ? problem(output) : null;
	const secs = ((performance.now() - start) / 1000).toFixed(1);
	if (ok && !wrong) {
		console.log(`ok    ${name} (${secs}s)`);
		return true;
	}
	failed = true;
	console.log(`FAIL  ${name} (${secs}s)\n${output}${wrong ? `\n${wrong}\n` : ''}`);
	return false;
}

async function rustChecks() {
	const packages =
		wants('engine') && wants('app') ? ['--workspace'] : ['-p', wants('engine') ? 'yomine' : 'yomine-tauri'];
	// Tauri's build reads this folder even when nothing is bundled.
	mkdirSync(join(UI, 'build'), { recursive: true });
	await check('clippy', 'cargo', [
		'clippy', ...packages, '--all-targets', '--', '-D', 'warnings', '-A', 'deprecated', '-A', 'clippy::all'
	]);
	// The tests share one UniDic dictionary, downloaded on the first run. Tests that start
	// together would each download it.
	const ready = await check('UniDic', 'cargo', ['run', '-q', '-p', 'yomine', '--example', 'segment', '--', '日本語']);
	if (!ready) return;
	await check('Rust tests', 'cargo', ['test', ...packages, '--', '--include-ignored'], {
		env: { YOMINE_REQUIRE_UNIDIC: '1' },
		problem: (output) => (/test result: ok\. [1-9]/.test(output) ? null : 'No Rust test ran.')
	});
}

async function uiChecks() {
	await Promise.all([
		check('svelte-check', 'pnpm', ['run', 'check'], { cwd: UI }),
		check('Prettier', 'pnpm', ['run', 'format:check'], { cwd: UI })
	]);
}

async function repoChecks() {
	await Promise.all([
		check('GitHub script syntax', 'sh', ['-ec', 'for f in .github/scripts/*.js; do node --check "$f"; done']),
		check('GitHub script tests', 'node', ['--test', '.github/scripts/*.test.js'], {
			problem: (output) => (/tests [1-9]/.test(output) ? null : 'No GitHub script test ran.')
		}),
		check('Python generator tests', 'python3', [
			'-m', 'unittest', 'discover', '-s', 'research/lexical', '-p', '*test*.py'
		], { problem: (output) => (/Ran [1-9]/.test(output) ? null : 'No Python test ran.') })
	]);
}

if (rust) {
	await require('cargo', ['clippy', '--version'], 'https://rustup.rs, then `rustup component add clippy`');
	await require('cargo', ['+nightly', 'fmt', '--version'], '`rustup toolchain install nightly -c rustfmt`');
}
if (wants('repo')) await require('python3', ['--version'], 'https://www.python.org/downloads/');
if (wants('ui')) {
	await require('pnpm', ['--version'], 'https://pnpm.io/installation');
	if (!existsSync(join(UI, 'node_modules'))) fail('Run `pnpm install` in src-tauri/ui first.');
}

await Promise.all([
	rust && check('rustfmt', 'cargo', ['+nightly', 'fmt', '--all', '--', '--check']),
	rust && rustChecks(),
	wants('ui') && uiChecks(),
	wants('repo') && repoChecks()
]);

const left = PARTS.filter((part) => !wants(part));
console.log(failed ? '\nChecks FAILED.' : '\nChecks passed.');
if (left.length > 0) console.log(`Not run: ${left.join(', ')}.`);
console.log('Never run here: actionlint (CI runs it), the installers, and the app itself.');
process.exit(failed ? 1 : 0);
