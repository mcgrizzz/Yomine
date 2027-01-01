// Compiling can't show whether the UI and Rust agree: commands, events and fields are matched by
// name at run time. This reads both sides' source and compares the names.
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import ts from 'typescript';
import { expect, test } from 'vitest';

const ROOT = join(import.meta.dirname, '../../..');
const UI = join(import.meta.dirname, '../src');

function sources(dir: string, extension: RegExp): string[] {
	return readdirSync(dir, { recursive: true, encoding: 'utf8' })
		.filter((file) => extension.test(file))
		.map((file) => readFileSync(join(dir, file), 'utf8'));
}

const rust = [
	...sources(join(ROOT, 'src'), /\.rs$/),
	...sources(join(ROOT, 'src-tauri/src'), /\.rs$/)
].join('\n');
const ui = sources(UI, /\.(ts|svelte)$/).join('\n');
const ipc = ts.createSourceFile(
	'ipc.ts',
	readFileSync(join(UI, 'lib/ipc.ts'), 'utf8'),
	ts.ScriptTarget.Latest,
	true
);

const camel = (s: string) => s.replace(/_(\w)/g, (_, c: string) => c.toUpperCase());

/** Splits `a: A, b: Map<B, C>` at the commas outside brackets. */
function split(list: string): string[] {
	const parts = [''];
	let depth = 0;
	for (const c of list.replace(/->/g, '')) {
		if ('<([{'.includes(c)) depth++;
		if ('>)]}'.includes(c)) depth--;
		if (c === ',' && depth === 0) parts.push('');
		else parts[parts.length - 1] += c;
	}
	return parts.map((p) => p.trim()).filter((p) => p !== '');
}

/** Every command registered with Tauri, with the arguments the UI has to pass. */
function commands(): Map<string, { required: string[]; optional: string[] }> {
	const registered = rust.match(/generate_handler!\[([^\]]*)\]/)![1];
	return new Map(
		split(registered).map((path) => {
			const name = path.split('::').at(-1)!;
			const found = rust.match(
				new RegExp(
					`#\\[tauri::command\\]\\s*pub (?:async )?fn ${name}(?:<[^(]*>)?\\(([^{]*?)\\)\\s*(?:->|\\{)`
				)
			);
			if (!found) throw new Error(`Can't find the command ${name} in Rust`);
			const args = { required: [] as string[], optional: [] as string[] };
			for (const arg of split(found[1])) {
				const [, key, type] = arg.match(/^(?:mut )?(\w+)\s*:\s*([\s\S]+)$/)!;
				if (/^(tauri::)?(AppHandle|State|Window|WebviewWindow)\b/.test(type)) continue;
				args[type.startsWith('Option<') ? 'optional' : 'required'].push(camel(key));
			}
			return [name, args];
		})
	);
}

function invocations(): { command: string; args: string[] }[] {
	const found: { command: string; args: string[] }[] = [];
	const visit = (node: ts.Node): void => {
		if (ts.isCallExpression(node) && node.expression.getText() === 'invoke') {
			const [command, args] = node.arguments;
			if (!ts.isStringLiteral(command) || (args && !ts.isObjectLiteralExpression(args))) {
				throw new Error(`Write the command and its arguments out: ${node.getText()}`);
			}
			found.push({
				command: command.text,
				args: args ? args.properties.map((p) => p.name!.getText()) : []
			});
		}
		node.forEachChild(visit);
	};
	visit(ipc);
	return found;
}

test('every command the UI calls exists in Rust and gets the arguments it takes', () => {
	const known = commands();
	const problems = invocations().flatMap(({ command, args }) => {
		const takes = known.get(command);
		if (!takes) return [`${command} isn't in generate_handler (src-tauri/src/lib.rs)`];
		const all = [...takes.required, ...takes.optional];
		return [
			...takes.required.filter((a) => !args.includes(a)).map((a) => `${command} needs ${a}`),
			...args.filter((a) => !all.includes(a)).map((a) => `${command} doesn't take ${a}`)
		];
	});
	expect(problems).toEqual([]);
	expect(invocations().length).toBeGreaterThan(0);
	expect(
		ui.match(/\binvoke\b.*@tauri-apps\/api\/core/g),
		'call commands from ipc.ts only'
	).toHaveLength(1);
});

test('every event the UI listens for is one Rust or the UI sends', () => {
	const names = [...rust.matchAll(/pub const \w+: &str = "([a-z-]+)";/g)].map((m) => m[1]);
	const own = [...ui.matchAll(/\bemit\('([^']+)'/g)].map((m) => m[1]);
	const heard = [...ui.matchAll(/\blisten(?:To)?(?:<[^(]*>)?\(\s*'([^']+)'/g)].map((m) => m[1]);
	expect(heard.length).toBeGreaterThan(0);
	expect(heard.filter((name) => !names.includes(name) && !own.includes(name))).toEqual([]);
});

test('every Tauri plugin the UI uses is allowed in the capabilities', () => {
	const { permissions } = JSON.parse(
		readFileSync(join(ROOT, 'src-tauri/capabilities/default.json'), 'utf8')
	) as { permissions: string[] };
	const plugins = [...ui.matchAll(/from '@tauri-apps\/plugin-([\w-]+)'/g)].map((m) => m[1]);
	expect(plugins.length).toBeGreaterThan(0);
	expect(plugins.filter((p) => !permissions.some((x) => x.startsWith(`${p}:`)))).toEqual([]);
});

/** Interfaces whose Rust struct has another name. Without an entry here, `X` is `XDto` or `X`. */
const RUST_NAME: Record<string, string> = {
	BatchFailure: 'Failure',
	BatchUndoResult: 'UndoResult',
	ExportCompletePayload: 'ExportComplete',
	Media: 'Match',
	MediaCandidate: 'Candidate',
	MediaReference: 'Reference',
	TmdbEpisode: 'Episode',
	WorkEpisode: 'LibraryEpisode'
};

/** Interfaces in ipc.ts that don't come from Rust. */
const UI_ONLY = ['DragDropHandlers'];
/** Fields the UI fills in itself. */
const UI_FIELDS = ['PoolVideo.subtitles_inside'];

function rustStructs(): Map<string, Set<string>[]> {
	const structs = new Map<string, Set<string>[]>();
	for (const [, name, body] of rust.matchAll(
		/^pub(?:\([^)]*\))? struct (\w+)(?:<[^{]*>)? \{\n([\s\S]*?)^\}/gm
	)) {
		const fields = new Set<string>();
		let attributes = '';
		for (const line of body.split('\n').map((l) => l.trim())) {
			if (line.startsWith('#[')) attributes += line;
			const field = line.match(/^(?:pub(?:\([^)]*\))? )?(\w+): (.*?),?$/);
			if (!field) continue;
			const flattened = /\bflatten\b/.test(attributes);
			const renamed = attributes.match(/rename = "(\w+)"/)?.[1];
			if (!/\bskip\b/.test(attributes)) {
				fields.add(flattened ? `...${field[2]}` : (renamed ?? field[1]));
			}
			attributes = '';
		}
		structs.set(name, [...(structs.get(name) ?? []), fields]);
	}
	return structs;
}

test('every field the UI reads or sets exists in the Rust struct', () => {
	const structs = rustStructs();
	const has = (fields: Set<string>, name: string): boolean =>
		fields.has(name) ||
		[...fields].some(
			(f) => f.startsWith('...') && structs.get(f.slice(3))?.some((inner) => has(inner, name))
		);
	const problems: string[] = [];
	let compared = 0;
	ipc.forEachChild((node) => {
		if (!ts.isInterfaceDeclaration(node) || UI_ONLY.includes(node.name.text)) return;
		const name = node.name.text;
		const known = RUST_NAME[name] ?? (structs.has(`${name}Dto`) ? `${name}Dto` : name);
		const candidates = structs.get(known);
		if (!candidates) {
			problems.push(`${name} has no Rust struct; add its name to RUST_NAME in this test`);
			return;
		}
		compared++;
		const fields = node.members
			.map((m) => m.name!.getText())
			.filter((f) => !UI_FIELDS.includes(`${name}.${f}`));
		const missing = candidates.map((c) => fields.filter((f) => !has(c, f)));
		const [fewest] = missing.sort((a, b) => a.length - b.length);
		problems.push(...fewest.map((f) => `${name}.${f} isn't in the Rust struct ${known}`));
	});
	expect(problems).toEqual([]);
	expect(compared).toBeGreaterThan(0);
});

test('Tauri packages are on the same minor version in the UI and Rust, or a release cannot build', () => {
	const rust = new Map(
		[
			...readFileSync(join(ROOT, 'Cargo.lock'), 'utf8').matchAll(
				/name = "(.+)"\nversion = "(\d+\.\d+)/g
			)
		].map(([, name, version]) => [name, version])
	);
	const ui = [
		...readFileSync(join(UI, '../pnpm-lock.yaml'), 'utf8').matchAll(
			/^ {2}'@tauri-apps\/(api|plugin-[\w-]+)@(\d+\.\d+)[^']*':$/gm
		)
	].map(([, name, version]) => [name === 'api' ? 'tauri' : `tauri-${name}`, version]);
	expect(ui.length).toBeGreaterThan(0);
	expect(ui).toEqual(ui.map(([name]) => [name, rust.get(name)]));
});
