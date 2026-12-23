// Stands in for Anki (AnkiConnect) and Yomitan on one port, and logs every request.
// `app.mjs start` runs it. Extra Anki actions for tests: `loadProfile`, `restoreNotes`, `quit`.
import { appendFileSync, existsSync, readFileSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';

const [port, stateFile, logFile] = process.argv.slice(2);
const FIELDS = ['Expression', 'Reading', 'Sentence', 'Audio', 'Picture'];

const note = (id, modelName, tags, values) => ({
	noteId: id,
	modelName,
	tags,
	cards: [id + 1],
	fields: Object.fromEntries(FIELDS.map((name, order) => [name, { value: values[name] ?? '', order }]))
});

/** Yomine ignores an Anki with no words in it, so each profile starts with this note. */
const FIRST = note(1, 'Mining', [], { Expression: '犬', Reading: 'いぬ', Sentence: '犬が走る。' });

/** `notes` holds every note ever made. A profile holds the ids it has, so two can share one. */
const state = existsSync(stateFile)
	? JSON.parse(readFileSync(stateFile, 'utf8'))
	: { profile: 'Test', profiles: { Test: [1] }, notes: { 1: FIRST } };

const have = () => state.profiles[state.profile];
const word = (id) => state.notes[id].fields.Expression?.value;

function find(query) {
	if (query === 'deck:*' || query.startsWith('edited:')) return have();
	if (query === 'note:"Mining"') return have();
	if (query.startsWith('nid:')) {
		const ids = query.slice(4).split(',').map(Number);
		return have().filter((id) => ids.includes(id));
	}
	throw new Error(`stand-in can't search for ${query}`);
}

const anki = {
	version: () => 6,
	getActiveProfile: () => state.profile,
	modelNamesAndIds: () => ({ Mining: 1 }),
	modelFieldNames: () => FIELDS,
	findNotes: ({ query }) => find(query),
	notesInfo: ({ notes }) => notes.map((id) => (have().includes(id) ? state.notes[id] : {})),
	getIntervals: ({ cards }) => cards.map(() => 1),
	storeMediaFile: ({ filename }) => filename,
	retrieveMediaFile: () => false,
	guiBrowse: () => [],
	guiSelectCard: () => true,
	addNote({ note: added }) {
		if (have().some((id) => word(id) === added.fields.Expression)) {
			throw new Error('cannot create note because it is a duplicate');
		}
		const id = Math.max(Date.now(), ...Object.keys(state.notes).map((n) => Number(n) + 1));
		const made = note(id, added.modelName, added.tags, added.fields);
		const attach = (files, reference) => {
			for (const { filename, fields } of files ?? []) {
				for (const field of fields) made.fields[field].value += reference(filename);
			}
		};
		attach(added.audio, (file) => `[sound:${file}]`);
		attach(added.picture, (file) => `<img src="${file}">`);
		state.notes[id] = made;
		have().push(id);
		return id;
	},
	updateNoteFields({ note: changed }) {
		for (const [name, value] of Object.entries(changed.fields)) {
			state.notes[changed.id].fields[name].value = value;
		}
		return null;
	},
	deleteNotes({ notes }) {
		state.profiles[state.profile] = have().filter((id) => !notes.includes(id));
		return null;
	},
	/** Brings back deleted notes, or gives this profile notes another one has. */
	restoreNotes({ notes }) {
		state.profiles[state.profile] = [...new Set([...have(), ...notes])];
		return null;
	},
	loadProfile({ name }) {
		state.profile = name;
		state.profiles[name] ??= [1];
		return true;
	},
	quit: () => true
};

const yomitan = {
	yomitanVersion: () => ({ version: 'stand-in' }),
	ankiCardFormats: () => [
		{
			name: 'Mining',
			type: 'term',
			deck: 'Mining',
			model: 'Mining',
			fields: {
				Expression: { value: '{expression}' },
				Reading: { value: '{reading}' },
				Sentence: { value: '{sentence}' }
			}
		}
	],
	termEntries: ({ term }) => ({
		dictionaryEntries: [
			{
				dictionaryIndex: 0,
				headwords: [{ term, reading: '', sources: [{ originalText: term }] }]
			}
		]
	}),
	ankiFields: ({ text, markers }) => ({
		fields: [Object.fromEntries(markers.map((m) => [m, m === 'expression' ? text : '']))],
		audioMedia: [],
		dictionaryMedia: []
	})
};

function answer(path, body) {
	if (path !== '/') {
		const handler = yomitan[path.slice(1)];
		return handler ? handler(body) : null;
	}
	try {
		const handler = anki[body.action];
		if (!handler) throw new Error('unsupported action');
		return { result: handler(body.params ?? {}), error: null };
	} catch (error) {
		return { result: null, error: error.message };
	}
}

createServer(async (request, response) => {
	let text = '';
	for await (const chunk of request) text += chunk;
	const body = text ? JSON.parse(text) : {};
	const reply = answer(request.url, body);
	writeFileSync(stateFile, JSON.stringify(state, null, 1));
	appendFileSync(logFile, JSON.stringify({ path: request.url, ...body, reply }).slice(0, 2000) + '\n');
	response.writeHead(reply === null ? 404 : 200, { 'Content-Type': 'application/json' });
	response.end(JSON.stringify(reply));
	if (body.action === 'quit') process.exit(0);
}).listen(Number(port), '127.0.0.1');
