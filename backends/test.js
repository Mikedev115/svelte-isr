// Runs the same checks against the shop in each language:
// node test.js [go python rust] [--dev]
// Needs `npm run build` in web/, a backend that starts with the commands below,
// and SVELTE_ISR_BIN if no release has been downloaded.
import assert from 'node:assert/strict';
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const here = import.meta.dirname;
const dev = process.argv.includes('--dev');
const chosen = process.argv.slice(2).filter((name) => !name.startsWith('--'));
const commands = {
	go: process.env.SHOP_GO?.split(' ') ?? ['go', 'run', '.'],
	python: process.env.SHOP_PYTHON?.split(' ') ?? ['uvicorn', 'main:app', '--port', '8080'],
	rust: process.env.SHOP_RUST?.split(' ') ?? ['cargo', 'run']
};
// only ffmpeg can tell whether an unknown file is a video
const refused = spawnSync('ffmpeg', ['-version']).status === 0 ? 415 : 500;
const SITE = 'http://127.0.0.1:3000';
const env = { ...process.env, SVELTE_ISR_TOKEN: 'secret', ADMIN_PASSWORD: 'latte' };
const login = { authorization: `Basic ${btoa('mali:latte')}` };

const get = async (url, headers = {}) => {
	const answer = await fetch(SITE + url, { headers, redirect: 'manual' });
	return { status: answer.status, headers: answer.headers, text: await answer.text() };
};
const post = (url, body, headers = login) =>
	fetch(SITE + url, { method: 'POST', body, headers, redirect: 'manual' });

function run([command, ...args], cwd) {
	const windows = process.platform === 'win32';
	const child = spawn(command, args, { cwd, env, stdio: ['ignore', 'ignore', 'inherit'], detached: !windows });
	return () =>
		new Promise((resolve) => {
			child.once('exit', resolve);
			// the whole group, because `go run` and `npm` start another process
			if (windows) execFileSync('taskkill', ['/pid', String(child.pid), '/t', '/f'], { stdio: 'ignore' });
			else process.kill(-child.pid);
		});
}

async function until(url, seconds) {
	for (const end = Date.now() + seconds * 1000; Date.now() < end; ) {
		if (await fetch(url).then(() => true, () => false)) return;
		await new Promise((resolve) => setTimeout(resolve, 100));
	}
	throw new Error(`${url} did not start in ${seconds} seconds`);
}

for (const name of chosen.length ? chosen : Object.keys(commands)) {
	fs.rmSync(path.join(here, 'web/media'), { recursive: true, force: true });
	let stopBackend = run(commands[name], path.join(here, name));
	const stopSite = run(['node', 'node_modules/svelte-isr/js/cli.js', dev ? 'dev' : 'start'], path.join(here, 'web'));
	let checks = 0;
	const check = (condition, what) => (assert.ok(condition, `${name}: ${what}`), checks++);
	try {
		// `go run` and `cargo run` compile first
		await until('http://127.0.0.1:8080/api/products', 180);
		await until(`${SITE}/api/products`, 30);

		let home = await get('/');
		check(home.status === 200 && home.text.includes('<h1>ร้านกาแฟ</h1>'), 'renders the page');
		check(home.text.includes('60 บาท') && home.text.includes('<html lang="th">'), 'with props and template');
		check(!home.headers.has('x-svelte-page') && !home.headers.has('x-isr-tags'), 'hides instructions');
		if (!dev) check((await get('/')).headers.get('x-isr') === 'HIT', 'keeps the page');

		check(home.text.includes('<svelte-island name="Search-') && !home.text.includes('id="props"'), 'sends only the island');
		if (!dev) {
			const scripts = [...home.text.matchAll(/<script type="module" async src="([^"]+)"/g)];
			check(scripts.length === 1 && scripts[0][1].includes('island-Search'), 'and its script');
			check(scripts[0].index < home.text.indexOf('<div id="app">'), 'before the page, to work while it arrives');
			check((await fetch(SITE + scripts[0][1])).headers.get('cache-control').includes('immutable'), 'for good');
		} else {
			const scripts = [...home.text.matchAll(/<script type="module"[^>]* src="([^"]+)"/g)].map(([, src]) => src);
			check(scripts.some((src) => src.includes('/wake/')), 'and its script');
			for (const src of scripts) check((await fetch(SITE + src)).status === 200, `which is there: ${src}`);
		}

		const product = (await get('/product/2')).text;
		check(product.includes('ชาไทย'), 'passes the path');
		check(product.includes('฿45.00'), 'writes money in Thai');
		check((await get('/product/9')).status === 404, 'passes the status');
		const api = await get('/api/products');
		check(JSON.parse(api.text)[0].price === 60, 'sends other answers on');

		check((await get('/admin')).status === 401, 'needs a login');
		const admin = await get('/admin', login);
		check(admin.text.includes('สวัสดี mali'), 'passes who it is');
		check(/private/.test(admin.headers.get('cache-control') ?? '') || dev, 'keeps it private');
		check(!admin.headers.has('x-isr'), 'and does not store it');

		let answer = await post('/admin/price', new URLSearchParams({ id: '1', price: '75' }));
		check(answer.status === 303 && answer.headers.get('location') === '/admin', 'passes a redirect');
		check(!answer.headers.has('x-isr-expire'), 'hides the expiry');
		check((await get('/')).text.includes('75 บาท'), 'the next visitor sees the new price');
		check((await get('/product/1')).text.includes('75 บาท'), 'on every page with that tag');

		const form = new FormData();
		form.set('id', '1');
		form.set('photo', new Blob([fs.readFileSync(path.join(here, '../bench/shop/coffee.png'))]), 'coffee.png');
		answer = await post('/admin/photo', form);
		check(answer.status === 303, `takes a photo (${answer.status})`);
		home = await get('/');
		const photo = /src="(\/media\/[^"]+\.webp)"/.exec(home.text)?.[1];
		check(photo, 'shows the photo');
		answer = await fetch(SITE + photo);
		check(answer.headers.get('content-type') === 'image/webp', 'as WebP');

		const bad = new FormData();
		bad.set('id', '1');
		bad.set('photo', new Blob(['not a photo']), 'x.png');
		check((await post('/admin/photo', bad)).status === refused, 'refuses what is not a photo');

		if (!dev) {
			check((await post('/_isr/expire/products', '', {})).status === 401, 'needs the token');
			await stopBackend();
			stopBackend = async () => {};
			check((await get('/')).status === 200, 'kept pages work without the backend');
			check((await get('/admin', login)).status === 502, 'others say that it is gone');
		}
		console.log(`${name.padEnd(8)}${checks} checks passed${dev ? ' (dev)' : ''}`);
	} finally {
		await Promise.all([stopBackend(), stopSite()]);
	}
}
