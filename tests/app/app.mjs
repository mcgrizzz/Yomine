// Starts, drives and stops the test build of Yomine. docs/TESTING_THE_APP.md explains it.
// Runs with the Node on Windows (`node.exe`), because WSL can't reach the app's debugging port.
import { execFileSync, spawn } from 'node:child_process';
import {
	existsSync, mkdirSync, openSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync
} from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const BOX = join(process.env.LOCALAPPDATA, 'yomine-app-test');
const DATA = join(BOX, 'data');
const PROOF = join(BOX, 'proof');
const RUN = join(BOX, 'run.json');
const ANKI_STATE = join(BOX, 'anki.json');
const ANKI_LOG = join(BOX, 'requests.log');
const EXE = 'yomine-app-test.exe';
const DEBUG_PORT = 19333;
const ANKI_PORT = 18765;

const SETTINGS = JSON.stringify({
	anki_model_mappings: {
		Mining: {
			term_field: 'Expression',
			reading_field: 'Reading',
			sentence_field: 'Sentence',
			sentence_audio_field: 'Audio',
			picture_field: 'Picture'
		}
	}
});

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const wsl = (path) => path.replace(/^(\w):/, (_, d) => `/mnt/${d.toLowerCase()}`).replaceAll('\\', '/');

async function until(what, secs, test) {
	const end = Date.now() + secs * 1000;
	for (;;) {
		const result = await test();
		if (result) return result;
		if (Date.now() > end) throw new Error(`Gave up after ${secs}s waiting for ${what}`);
		await sleep(250);
	}
}

/** Windows reuses process ids, so the id alone could be someone else's program. */
function runningApp() {
	if (!existsSync(RUN)) return null;
	const { pid } = JSON.parse(readFileSync(RUN, 'utf8'));
	const list = execFileSync('tasklist', ['/FI', `PID eq ${pid}`, '/FI', `IMAGENAME eq ${EXE}`, '/NH'], {
		encoding: 'utf8'
	});
	return list.includes(EXE) ? pid : null;
}

async function anki(action, params = {}) {
	const response = await fetch(`http://127.0.0.1:${ANKI_PORT}/`, {
		method: 'POST',
		body: JSON.stringify({ action, version: 6, params })
	});
	const { result, error } = await response.json();
	if (error) throw new Error(`Stand-in Anki: ${error}`);
	return result;
}

async function connect(secs = 5) {
	const page = await until('the app window', secs, async () => {
		const response = await fetch(`http://127.0.0.1:${DEBUG_PORT}/json/list`).catch(() => null);
		return (await response?.json())?.find((t) => t.type === 'page' && !t.url.includes('themes'));
	});
	const socket = new WebSocket(page.webSocketDebuggerUrl);
	await new Promise((r) => socket.addEventListener('open', r, { once: true }));
	let last = 0;
	const send = (method, params = {}) =>
		new Promise((done, failed) => {
			const id = ++last;
			socket.addEventListener('message', function listen({ data }) {
				const message = JSON.parse(data);
				if (message.id !== id) return;
				socket.removeEventListener('message', listen);
				if (message.error) failed(new Error(message.error.message));
				else done(message.result);
			});
			socket.send(JSON.stringify({ id, method, params }));
		});
	const run = async (expression) => {
		const { result, exceptionDetails: problem } = await send('Runtime.evaluate', {
			expression,
			awaitPromise: true,
			returnByValue: true
		});
		if (problem) throw new Error(problem.exception?.description ?? problem.text);
		return result.value;
	};
	return { send, run, close: () => socket.close() };
}

/** Runs in the page, so it can't use anything from this file. */
function locate(wanted, selector) {
	const names = (e) => [
		e.innerText?.trim(), e.getAttribute('aria-label'), e.getAttribute('placeholder'), e.title,
		e.labels?.[0]?.innerText.trim()
	].filter(Boolean);
	const shown = [...document.querySelectorAll(wanted.startsWith('css:') ? wanted.slice(4) : selector)]
		.filter((e) => e.getClientRects().length > 0);
	const matches = wanted.startsWith('css:')
		? shown
		: [(n) => n === wanted, (n) => n.startsWith(wanted), (n) => n.includes(wanted)]
				.map((test) => shown.filter((e) => names(e).some(test)))
				.find((found) => found.length > 0) ?? [];
	let why = `Nothing here is called "${wanted}". There is: ${shown.map((e) => names(e)[0]).filter(Boolean).join(' | ').slice(0, 1500)}`;
	for (const e of matches) {
		if (e.disabled) {
			why = `"${wanted}" is disabled. ${e.title}`;
			continue;
		}
		e.scrollIntoView({ block: 'center' });
		const box = e.getBoundingClientRect();
		const point = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
		const top = document.elementFromPoint(point.x, point.y);
		if (e.contains(top) || [...(e.labels ?? [])].some((label) => label.contains(top))) return point;
		why = `"${wanted}" is covered by "${top?.innerText?.trim().slice(0, 80)}"`;
	}
	return { why };
}

const CLICKABLE = 'button, a, label, summary, select, input, [role=menuitem], [role=option], [role=tab]';
const TYPABLE = 'input, textarea, [contenteditable=true]';

async function click(app, wanted, selector = CLICKABLE) {
	const { x, y, why } = await app.run(`(${locate})(${JSON.stringify(wanted)}, ${JSON.stringify(selector)})`);
	if (why) throw new Error(why);
	await app.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
	for (const type of ['mousePressed', 'mouseReleased']) {
		await app.send('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 });
	}
	await sleep(300);
}

async function key(app, name, modifiers = 0) {
	const codes = { Escape: 27, Enter: 13, Tab: 9, ArrowDown: 40, ArrowUp: 38, F5: 116, a: 65 };
	const event = { key: name, code: name === 'a' ? 'KeyA' : name, windowsVirtualKeyCode: codes[name], modifiers };
	if (!event.windowsVirtualKeyCode) throw new Error(`Use one of these keys: ${Object.keys(codes).join(', ')}`);
	await app.send('Input.dispatchKeyEvent', { type: name === 'Enter' ? 'keyDown' : 'rawKeyDown', ...event, ...(name === 'Enter' && { text: '\r' }) });
	await app.send('Input.dispatchKeyEvent', { type: 'keyUp', ...event });
	await sleep(300);
}

const has = (text) => `document.body.innerText.includes(${JSON.stringify(text)})`;

/** Yomine enables Pool Mining once its dictionaries are loaded. */
async function ready(app) {
	let told = '';
	await until('the dictionaries to load', 900, async () => {
		await app.run(`document.querySelector('.menu-trigger[aria-expanded=false]') && [...document.querySelectorAll('.menu-trigger')].find((b) => b.innerText === 'Mining').click()`);
		await sleep(100);
		const done = await app.run(`[...document.querySelectorAll('.menu-panel button')].some((b) => b.innerText.startsWith('Pool Mining') && !b.disabled)`);
		await app.run(`document.body.click()`);
		const progress = await app.run(`document.querySelector('.init-pill')?.innerText ?? ''`);
		const step = progress.replace(/[\d.,%/]+.*$/, '').trim();
		if (step && step !== told) console.log((told = step));
		if (!done) await sleep(1000);
		return done;
	});
}

const commands = {
	reset(settings = SETTINGS) {
		if (runningApp()) throw new Error('Yomine is running. Use `stop` first.');
		mkdirSync(DATA, { recursive: true });
		for (const name of readdirSync(DATA)) {
			if (name !== 'dictionaries') rmSync(join(DATA, name), { recursive: true });
		}
		for (const file of [ANKI_STATE, ANKI_LOG]) rmSync(file, { force: true });
		writeFileSync(join(DATA, 'settings.json'), settings);
		console.log(`Fresh data in ${wsl(DATA)}`);
	},

	settings(changes) {
		if (runningApp()) throw new Error('Yomine is running. Use `stop` first.');
		const file = join(DATA, 'settings.json');
		const settings = JSON.parse(readFileSync(file, 'utf8'));
		writeFileSync(file, JSON.stringify({ ...settings, ...JSON.parse(changes) }));
	},

	async start() {
		if (runningApp()) throw new Error('Already running. Use `stop` first.');
		if (!existsSync(join(DATA, 'settings.json'))) commands.reset();
		mkdirSync(PROOF, { recursive: true });
		const standIns = fileURLToPath(new URL('stand-ins.mjs', import.meta.url));
		await anki('quit').catch(() => null);
		spawn(process.execPath, [standIns, String(ANKI_PORT), ANKI_STATE, ANKI_LOG], {
			detached: true,
			stdio: ['ignore', 'ignore', openSync(join(BOX, 'stand-ins.log'), 'w')]
		}).unref();
		await until('the stand-ins', 10, () => anki('version').catch(() => null));

		const log = openSync(join(BOX, 'app.log'), 'w');
		const child = spawn(join(BOX, EXE), ['--data-dir', DATA], {
			detached: true,
			stdio: ['ignore', log, log],
			env: {
				...process.env,
				WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${DEBUG_PORT}`,
				WEBVIEW2_USER_DATA_FOLDER: join(BOX, 'webview')
			}
		});
		child.unref();
		writeFileSync(RUN, JSON.stringify({ pid: child.pid }));
		const app = await connect(60);
		await until('the page', 30, () => app.run(`!!document.querySelector('.menu-trigger')`));
		await ready(app);
		app.close();
		console.log(`Ready. Data: ${wsl(DATA)}\nLogs: app.log, stand-ins.log and requests.log in ${wsl(BOX)}`);
	},

	async stop() {
		const pid = runningApp();
		if (pid) execFileSync('taskkill', ['/F', '/T', '/PID', String(pid)], { stdio: 'ignore' });
		await anki('quit').catch(() => null);
		rmSync(RUN, { force: true });
		console.log(`${pid ? 'Stopped' : 'Was not running'}. Proof: ${wsl(PROOF)}`);
	},

	click: (wanted) => withApp((app) => click(app, wanted)),
	key: (name) => withApp((app) => key(app, name)),

	type: (wanted, text) =>
		withApp(async (app) => {
			await click(app, wanted, TYPABLE);
			await key(app, 'a', 2);
			await app.send('Input.insertText', { text });
			await sleep(300);
		}),

	read: (selector) =>
		withApp(async (app) =>
			console.log(
				await app.run(
					selector
						? `[...document.querySelectorAll(${JSON.stringify(selector)})].map((e) => e.innerText.trim()).join('\\n')`
						: `([...document.querySelectorAll('.dialog')].pop() ?? document.body).innerText`
				)
			)
		),

	wait: (text, secs = 30) =>
		withApp((app) => until(`"${text}" to show`, Number(secs), () => app.run(has(text)))),
	gone: (text, secs = 30) =>
		withApp((app) => until(`"${text}" to go`, Number(secs), async () => !(await app.run(has(text))))),

	eval: (expression) => withApp(async (app) => console.log(await app.run(expression))),

	drop: (file) =>
		withApp((app) => {
			const path = resolve(file);
			if (!existsSync(path)) throw new Error(`No file at ${path}. Use a relative path, or \`wslpath -w\`.`);
			return app.run(`window.__TAURI__.event.emit('tauri://drag-drop', ${JSON.stringify({ paths: [path], position: { x: 400, y: 300 } })})`);
		}),

	shot: (name) =>
		withApp(async (app) => {
			const { data } = await app.send('Page.captureScreenshot', { format: 'png' });
			const file = join(PROOF, `${name}.png`);
			writeFileSync(file, Buffer.from(data, 'base64'));
			console.log(wsl(file));
		}),

	async anki(action, params = '{}') {
		console.log(JSON.stringify(await anki(action, JSON.parse(params)), null, 1));
	},

	/** Yomine syncs when its window gets focus, at most every 5 seconds. */
	sync: () =>
		withApp(async (app) => {
			const from = statSync(ANKI_LOG).size;
			const since = () => readFileSync(ANKI_LOG).subarray(from).toString();
			await until('Yomine to sync', 12, async () => {
				await app.run(`window.dispatchEvent(new Event('focus'))`);
				await sleep(500);
				return since().includes('"deck:*"');
			});
			let seen;
			while (seen !== (seen = since())) await sleep(1000);
		}),

	async sql(query) {
		process.removeAllListeners('warning');
		const { DatabaseSync } = await import('node:sqlite');
		const db = new DatabaseSync(join(DATA, 'yomine.db'), { readOnly: true });
		console.log(JSON.stringify(db.prepare(query).all(), null, 1));
	}
};

async function withApp(use) {
	if (!runningApp()) throw new Error('Yomine isn\'t running. Use `start` first.');
	const app = await connect();
	try {
		await use(app);
	} finally {
		app.close();
	}
}

const [name, ...args] = process.argv.slice(2);
try {
	if (!commands[name]) throw new Error(`Commands: ${Object.keys(commands).join(', ')}`);
	await commands[name](...args);
} catch (error) {
	console.error(error.message);
	process.exitCode = 1;
}
