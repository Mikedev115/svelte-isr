// Runs the three shops one after another and measures what visitors and the
// server would notice. Needs wrk and Playwright. See README.md.
//
// `node run.js [ours next kit]`. With ROUNDS=7 all of it is done seven times, in
// another order each time, and the median counts: whatever else the computer does
// then hits every shop.
import { execFile, spawn } from 'node:child_process';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import os from 'node:os';
import { setTimeout as sleep } from 'node:timers/promises';
import { promisify } from 'node:util';

const { chromium } = createRequire(import.meta.url)('playwright');
const run = promisify(execFile);
const RUNS = 5;
const shops = {
	'svelte-isr': { port: 4001, dir: 'ours', start: [process.env.SHOP ?? 'target/release/shop'] },
	'Next.js': { port: 4002, dir: 'next', start: ['node', 'node_modules/next/dist/bin/next', 'start', '-p', '4002'], env: { NEXT_TELEMETRY_DISABLED: '1' } },
	SvelteKit: { port: 4003, dir: 'kit', start: ['node', 'build'], env: { PORT: '4003', ORIGIN: 'http://127.0.0.1:4003' } }
};
const only = process.argv.slice(2);
const rounds = Number(process.env.ROUNDS ?? 1);
const db = (path) => fetch(`http://127.0.0.1:4000${path}`).then((answer) => answer.json());
const median = (list) => list.toSorted((a, b) => a - b)[Math.floor(list.length / 2)];

const database = spawn('node', ['db.js'], { stdio: 'inherit' });
const results = fs.existsSync('results.json') ? JSON.parse(fs.readFileSync('results.json')) : {};
await sleep(500);
const chosen = Object.entries(shops).filter(([, shop]) => !only.length || only.includes(shop.dir));
const measured = {};
for (let round = 0; round < rounds; round++) for (const [name, shop] of turn(chosen, round)) {
	const server = spawn(shop.start[0], shop.start.slice(1), { cwd: shop.dir, stdio: 'ignore', env: { ...process.env, NODE_ENV: 'production', ...shop.env } });
	try {
		const result = await measure(`http://127.0.0.1:${shop.port}`, server.pid);
		console.log(`round ${round + 1} of ${rounds}`, name, JSON.stringify(result));
		(measured[name] ??= []).push(result);
	} finally {
		server.kill();
	}
}
for (const [name, list] of Object.entries(measured)) {
	const keys = Object.keys(list[0]);
	results[name] = Object.fromEntries(keys.map((key) => [key, median(list.map((result) => result[key]))]));
}
console.table(results);
fs.writeFileSync('results.json', JSON.stringify(results, null, '\t') + '\n');
database.kill();

/** Starts with another shop in each round, and goes the other way every second time. */
function turn(list, round) {
	const start = round % list.length;
	const turned = [...list.slice(start), ...list.slice(0, start)];
	return round % 2 ? turned.reverse() : turned;
}

async function visit(url) {
	const start = performance.now();
	const answer = await fetch(url).catch(() => ({ status: 0, text: () => '' }));
	const html = await answer.text();
	return { status: answer.status, ms: performance.now() - start, price: /(\d+)(?:<!-- -->)? บาท/.exec(html)?.[1] };
}

async function measure(url, pid) {
	for (let i = 0; i < 200 && (await visit(url)).status !== 200; i++) await sleep(100);
	await photosAreReady(url);
	const result = await browse(url);

	// 64 visitors at once, for 8 seconds
	const before = await db('/queries');
	const { stdout } = await run('wrk', ['-t2', '-c64', '-d8s', '--latency', '-H', 'Accept-Encoding: gzip, br', url]);
	// the same with one processor core for each, because Node uses only one
	const cores = os.availableParallelism();
	await run('taskset', ['-a', '-cp', '0', String(pid)]);
	const single = await run('taskset', ['-c', `1-${cores - 1}`, 'wrk', '-t2', '-c64', '-d5s', '-H', 'Accept-Encoding: gzip, br', url]);
	await run('taskset', ['-a', '-cp', `0-${cores - 1}`, String(pid)]);
	const perSecond = (text) => Math.round(Number(/Requests\/sec:\s+([\d.]+)/.exec(text)[1]));
	result.requestsPerSecondOneCore = perSecond(single.stdout);
	const ms = (text) => parseFloat(text) * (text.endsWith('us') ? 0.001 : text.endsWith('ms') ? 1 : 1000);
	result.requestsPerSecond = perSecond(stdout);
	result.p99ms = ms(/99%\s+(\S+)/.exec(stdout)[1]);
	result.queries = (await db('/queries')) - before;
	result.errors = Number(/Non-2xx or 3xx responses: (\d+)/.exec(stdout)?.[1] ?? 0);
	result.memoryMB = Math.round(Number(/VmRSS:\s+(\d+)/.exec(fs.readFileSync(`/proc/${pid}/status`, 'utf8'))[1]) / 1024);

	// a price changes, then 100 visitors come at the same moment
	const price = String(100 + Math.floor(Math.random() * 800));
	await db(`/price?is=${price}`);
	await fetch(`${url}/refresh`, { method: 'POST' }).catch(() => {});
	const start = await db('/queries');
	const crowd = await Promise.all(Array.from({ length: 100 }, () => visit(url)));
	result.crowdQueries = (await db('/queries')) - start;
	result.crowdSawNewPrice = crowd.filter((one) => one.price === price).length;

	// the database goes down for longer than a page stays fresh
	await visit(url);
	await db('/up?is=false');
	const outage = [];
	for (let i = 0; i < 20; i++) {
		outage.push((await visit(url)).status);
		await sleep(400);
	}
	result.okInOutage = outage.filter((status) => status === 200).length / outage.length;
	await db('/up?is=true');
	return result;
}

/** The others make their images in the build or on request, svelte-isr after the start. */
async function photosAreReady(url) {
	const html = await (await fetch(url)).text();
	for (const file of new Set(html.match(/\/media\/[^ "]+\.avif/g))) {
		// kept for a minute only: this is still WebP
		while ((await fetch(url + file)).headers.get('cache-control') === 'public, max-age=60') await sleep(1000);
	}
}

/** A phone on slow 4G: 1.6 Mbit/s, 150 ms, a processor four times slower. */
async function browse(url) {
	const browser = await chromium.launch();
	const samples = [];
	for (let i = 0; i <= RUNS; i++) {
		const context = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 2 });
		const page = await context.newPage();
		const network = await context.newCDPSession(page);
		await network.send('Network.enable');
		await network.send('Network.emulateNetworkConditions', { offline: false, latency: 150, downloadThroughput: 200_000, uploadThroughput: 94_000 });
		await network.send('Emulation.setCPUThrottlingRate', { rate: 4 });
		const types = new Map();
		const bytes = { total: 0, Script: 0, Image: 0, Document: 0 };
		network.on('Network.responseReceived', ({ requestId, type }) => types.set(requestId, type));
		network.on('Network.loadingFinished', ({ requestId, encodedDataLength }) => {
			bytes.total += encodedDataLength;
			bytes[types.get(requestId)] = (bytes[types.get(requestId)] ?? 0) + encodedDataLength;
		});
		await page.addInitScript(() => {
			const poll = setInterval(() => {
				document.querySelector('button')?.click();
				if (document.querySelector('header span')?.textContent !== 'ตะกร้า 0' && document.querySelector('header span')) {
					window.ready = performance.now();
					clearInterval(poll);
				}
			}, 20);
			new PerformanceObserver((list) => (window.lcp = list.getEntries().at(-1).startTime)).observe({ type: 'largest-contentful-paint', buffered: true });
		});
		await page.goto(url, { waitUntil: 'load' });
		await sleep(1000);
		const { lcp, ready } = await page.evaluate(() => ({ lcp: window.lcp, ready: window.ready }));
		// the first run fills image caches
		if (i > 0) samples.push({ lcp, ready, bytes });
		await context.close();
	}
	await browser.close();
	const kb = (type) => Math.round(median(samples.map((sample) => sample.bytes[type])) / 100) / 10;
	return {
		lcpMs: Math.round(median(samples.map((sample) => sample.lcp))),
		totalKB: kb('total'),
		scriptKB: kb('Script'),
		imageKB: kb('Image'),
		interactiveMs: Math.round(median(samples.map((sample) => sample.ready)))
	};
}
