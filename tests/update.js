// The notice about a newer version: node --test tests/update.js
import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { after, test } from 'node:test';
import { isNewer, look, wanted } from '../js/update.js';

const DAY = 24 * 60 * 60 * 1000;
const now = Date.now();
const temporary = fs.mkdtempSync(path.join(os.tmpdir(), 'svelte-isr-update-'));
let asked = 0;
let answer = '';
const github = http.createServer((request, response) => {
	asked++;
	if (answer === 'silence') return;
	response.writeHead(answer ? 302 : 503, answer ? { location: answer } : {}).end();
});
await new Promise((resolve) => github.listen(0, '127.0.0.1', resolve));
after(() => {
	github.close();
	github.closeAllConnections();
	fs.rmSync(temporary, { recursive: true });
});

const release = (version) => `https://github.com/Mikedev115/svelte-isr/releases/tag/v${version}`;
let projects = 0;
const project = () => {
	const folder = path.join(temporary, `project-${projects++}`);
	fs.mkdirSync(folder);
	return folder;
};
const ask = (options) =>
	look({
		current: '0.2.1',
		latest: `http://127.0.0.1:${github.address().port}/`,
		folder: path.join(temporary, 'not', 'there', 'yet'),
		agent: 'npm/11.0.0 node/v22',
		now,
		...options
	});

test('says what is new and how to get it, once a day in each project', async () => {
	answer = release('0.3.0');
	const [one, other] = [project(), project()];
	const text = await ask({ project: one });
	assert.match(text, /svelte-isr 0\.3\.0 is available, this is 0\.2\.1/);
	assert.match(text, /npm install -D https:\/\/github\.com\/\S+\/v0\.3\.0\.tar\.gz$/);
	const before = asked;
	assert.equal(await ask({ project: one, now: now + DAY - 1000 }), null);
	assert.equal(asked, before, 'and does not ask again');
	assert.ok(await ask({ project: other }));
	assert.ok(await ask({ project: one, now: now + DAY + 1000 }));
	assert.ok(await ask({ project: one, now: now - 40 * DAY }), 'the clock was wrong');
});

test('fits the project', async () => {
	answer = release('0.3.0');
	const rust = project();
	fs.writeFileSync(path.join(rust, 'Cargo.toml'), '[dependencies]\nsvelte-isr = { git = "x" }\n');
	assert.match(await ask({ project: rust }), /tar\.gz\n  cargo update -p svelte-isr$/);
	const other = project();
	fs.writeFileSync(path.join(other, 'Cargo.toml'), '[dependencies]\naxum = "0.8"\n');
	const text = await ask({ project: other, agent: 'pnpm/10.1.0 npm/? node/v22' });
	assert.ok(!text.includes('cargo') && text.includes('pnpm add -D'), text);
});

test('is quiet when there is nothing to do or nothing to trust', async () => {
	for (const location of [release('0.2.1'), release('0.2.0'), release('0.3.0-beta.1'), '/login', release('9.9.9%1b[2J')]) {
		answer = location;
		assert.equal(await ask({ project: project() }), null, location);
	}
	answer = '';
	const failed = project();
	assert.equal(await ask({ project: failed }), null);
	answer = release('0.3.0');
	assert.ok(await ask({ project: failed }), 'a failure does not count as asked');
	await assert.rejects(ask({ project: project(), latest: 'http://127.0.0.1:9/' }));
	answer = 'silence';
	await assert.rejects(ask({ project: project(), signal: AbortSignal.timeout(100) }));
});

test('only speaks to people', () => {
	assert.ok(wanted({}, true) && wanted({ CI: 'false' }, true));
	assert.ok(!wanted({}, false) && !wanted({}, undefined), 'no terminal');
	for (const env of [{ CI: 'true' }, { CI: '1' }, { NO_UPDATE_NOTIFIER: '' }, { NODE_ENV: 'test' }]) {
		assert.ok(!wanted(env, true), JSON.stringify(env));
	}
});

test('compares numbers, not letters', () => {
	for (const [one, other, newer] of [
		['0.10.0', '0.9.9', true],
		['1.0.0', '0.99.99', true],
		['0.2.10', '0.2.9', true],
		['0.2.1', '0.2.1', false],
		['0.2.9', '0.3.0', false],
		['0.3.0', '0.3.0-beta.1', false]
	]) {
		assert.equal(isNewer(one, other), newer, `${one} ${other}`);
	}
});
