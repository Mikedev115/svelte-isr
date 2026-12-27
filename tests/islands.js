// Islands wake while the page is still arriving: node --test tests/islands.js
// Needs Chrome, or CHROME with the path of one. js/islands.js runs as it is, with a
// stand-in for Svelte, and the page comes in pieces, when a test says so.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { after, before, test } from 'node:test';

const chrome = [
	process.env.CHROME,
	'/usr/bin/google-chrome',
	'/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
	`${process.env.PROGRAMFILES}\\Google\\Chrome\\Application\\chrome.exe`
].find((file) => file && fs.existsSync(file));
// a machine that tests everything must not leave this out in silence
const skip = !chrome && !process.env.CI && 'there is no Chrome';

const island = (name, props, when = 'load') =>
	`<svelte-island name="${name}" when="${when}" style="display:contents"><button>${name}</button>` +
	`<script type="application/json">${JSON.stringify(props)}</script></svelte-island>`;
const wakes = (name) => `import { wake } from 'svelte-isr/islands'; wake('${name}', ${component});`;
/** Counts its starts, and shows its props once it is clicked. */
const component = `(target, props) => {
	if (props.broken) throw new Error('broken');
	const button = target.firstElementChild;
	button.dataset.starts = Number(button.dataset.starts ?? 0) + 1;
	button.onclick = () => (button.textContent = props.text);
}`;
const head = (scripts, more = '') => `<!doctype html><title>x</title>${more}
	<!-- browsers wait for a first kilobyte before they show anything ${' '.repeat(1500)} -->
	<script type="importmap">{"imports": {"svelte": "/svelte.js", "svelte-isr/islands": "/islands.js"}}</script>
	<script type="application/json" id="islands">{"Map": "/late/Map.js"}</script>
	${scripts.map((name) => `<script type="module" async src="/wake/${name}.js"></script>`).join('')}
	<div id="app">`;

let page; // the answer that is still being written
let held = new Map(); // scripts that are not sent yet
const asked = [];
const server = http.createServer((request, response) => {
	const [, kind, file] = request.url.split('/');
	asked.push(request.url);
	if (kind === 'page') {
		// or Chrome lets a second visit wait for the first
		response.writeHead(200, { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store' });
		return page(response);
	}
	const send = (text) => response.writeHead(200, { 'content-type': 'text/javascript' }).end(text);
	if (kind === 'svelte.js') return send('export const hydrate = (Component, { target, props }) => Component(target, props);');
	if (kind === 'islands.js') return send(fs.readFileSync(new URL('../js/islands.js', import.meta.url)));
	if (kind !== 'wake' && kind !== 'late') return response.writeHead(404).end();
	const text = wakes(file.replace('.js', ''));
	if (held.has(file)) held.set(file, () => send(text));
	else send(text);
});

let browser, folder, socket;
const answers = new Map();
let last = 0;
const call = (method, params = {}, sessionId) =>
	new Promise((resolve, reject) => {
		answers.set(++last, ({ result, error }) => (error ? reject(new Error(error.message)) : resolve(result)));
		socket.send(JSON.stringify({ id: last, method, params, sessionId }));
	});

before(async () => {
	if (skip) return;
	await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
	folder = fs.mkdtempSync(path.join(os.tmpdir(), 'svelte-isr-islands-'));
	const flags = ['--headless=new', '--remote-debugging-port=0', '--no-first-run', '--no-sandbox', '--disable-gpu'];
	browser = spawn(chrome, [...flags, `--user-data-dir=${folder}`, 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
	const address = await new Promise((resolve, reject) => {
		let text = '';
		browser.stderr.on('data', (data) => {
			const found = /ws:\/\/\S+/.exec((text += data));
			if (found) resolve(found[0]);
		});
		browser.once('exit', () => reject(new Error(`Chrome did not start: ${text}`)));
	});
	socket = new WebSocket(address);
	await new Promise((resolve) => (socket.onopen = resolve));
	socket.onmessage = ({ data }) => {
		const answer = JSON.parse(data);
		answers.get(answer.id)?.(answer);
	};
});
after(async () => {
	if (skip) return;
	const gone = new Promise((resolve) => browser.once('exit', resolve));
	await call('Browser.close').catch(() => {});
	await gone;
	server.close();
	server.closeAllConnections();
	fs.rmSync(folder, { recursive: true, force: true, maxRetries: 20, retryDelay: 100 });
});

/** Opens a page, and gives what writes more of it and what asks the browser. */
async function open(t, first, hold = []) {
	held = new Map(hold.map((file) => [file, undefined]));
	asked.length = 0;
	const arrived = new Promise((resolve) => (page = resolve));
	const { targetId } = await call('Target.createTarget', { url: 'about:blank' });
	const { sessionId } = await call('Target.attachToTarget', { targetId, flatten: true });
	// not awaited: some versions answer only when the page has ended
	call('Page.navigate', { url: `http://127.0.0.1:${server.address().port}/page/${targetId}` }, sessionId).catch(() => {});
	const response = await arrived;
	response.write(first);
	t.after(() => (response.end(), call('Target.closeTarget', { targetId })));
	const ask = async (expression) => {
		const { result, exceptionDetails } = await call('Runtime.evaluate', { expression, returnByValue: true }, sessionId);
		if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
		return result.value;
	};
	const until = async (expression) => {
		for (const end = Date.now() + 5000; Date.now() < end; await new Promise((resolve) => setTimeout(resolve, 20))) {
			if (await ask(expression).catch(() => false)) return;
		}
		assert.fail(`never: ${expression}`);
	};
	return {
		ask,
		until,
		write: (text) => response.write(text),
		end: async (text = '') => {
			response.end(`${text}</div>`);
			await until(`document.readyState !== 'loading'`);
		}
	};
}

const started = (n) => `document.querySelectorAll('button')[${n}]?.dataset.starts === '1'`;
const starts = `[...document.querySelectorAll('button')].map((button) => button.dataset.starts ?? '0').join()`;
const settle = () => new Promise((resolve) => setTimeout(resolve, 200));

test('a button works while the rest is still on its way', { skip }, async (t) => {
	const site = await open(t, `${head(['Search'])}<header>${island('Search', { text: 'found' })}</header><p>first`);
	await site.until(started(0));
	assert.equal(await site.ask(`document.querySelector('button').click(), document.querySelector('button').textContent`), 'found');
	assert.equal(await site.ask('document.readyState'), 'loading');
	// one that comes later does not wait for the end either
	site.write(`</p>${island('Search', { text: 'again' })}<p>more`);
	await site.until(started(1));
	assert.equal(await site.ask('document.readyState'), 'loading');
	await site.end(`</p>${island('Search', { text: 'last' })}`);
	await site.until(started(2));
	await settle();
	assert.equal(await site.ask(starts), '1,1,1');
});

test('half of an island is left alone', { skip }, async (t) => {
	const all = island('Search', { text: 'a long text' });
	const half = all.indexOf('long');
	const site = await open(t, `${head(['Search'])}<main>${all}<p>x</p>${all.slice(0, half)}`);
	await site.until(started(0));
	// such as a chat window, or an extension of the browser
	await site.ask(`document.body.append(document.createElement('aside')), document.documentElement.append(document.createElement('aside'))`);
	await settle();
	assert.equal(await site.ask(starts), '1,0');
	site.write(`${all.slice(half)}<p>x`);
	await site.until(started(1));
	await site.end();
	assert.equal(await site.ask(`document.querySelectorAll('button')[1].click(), document.querySelectorAll('button')[1].textContent`), 'a long text');
});

test('scripts may come after the page, in any order', { skip }, async (t) => {
	const site = await open(t, `${head(['Search', 'Cart'])}${island('Search', {})}${island('Cart', {})}${island('Search', {})}`, ['Search.js']);
	await site.until(started(1));
	assert.equal(await site.ask(starts), '0,1,0');
	await site.end();
	held.get('Search.js')();
	await site.until(started(2));
	assert.equal(await site.ask(starts), '1,1,1');
});

test('one that fails does not stop the others', { skip }, async (t) => {
	const site = await open(t, `${head(['Search'])}${island('Search', { broken: true })}${island('Search', {})}<p>x`);
	await site.until(started(1));
	await site.end();
	assert.equal(await site.ask(starts), '0,1');
});

test('the script of a distant one is fetched near the screen', { skip }, async (t) => {
	const site = await open(t, `${head(['Search'])}${island('Search', {})}<div style="height:5000px"></div>${island('Map', {}, 'visible')}<p>x`);
	await site.until(started(0));
	await settle();
	assert.ok(!asked.includes('/late/Map.js'));
	await site.ask(`document.querySelectorAll('button')[1].scrollIntoView()`);
	await site.until(started(1));
	assert.equal(await site.ask('document.readyState'), 'loading');
	await site.end();
	assert.equal(await site.ask(starts), '1,1');
});

test('a tab that nobody looks at has no frames', { skip }, async (t) => {
	const none = '<script>requestAnimationFrame = () => 0</script>';
	const site = await open(t, `${head(['Search'], none)}`);
	await settle();
	await site.end(island('Search', {}));
	await site.until(started(0));
});
