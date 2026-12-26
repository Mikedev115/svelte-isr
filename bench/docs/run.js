// Opens the same documentation in the three sites and measures what a visitor
// would notice. `node run.js [rounds] [small|large]`. See ../README.md.
//
// The sites take turns in each round, so that whatever else the computer does
// hits all of them.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';

const rounds = Number(process.argv[2] ?? 5);
const sizes = process.argv[3] ? [process.argv[3]] : ['small', 'large'];
const here = import.meta.dirname;
const env = { ...process.env, NODE_ENV: 'production', NEXT_TELEMETRY_DISABLED: '1' };
const ours = path.resolve(here, process.env.SVELTE_ISR_BIN ?? '../../target/release/svelte-isr');
const servers = [
	['node', ['backend.js'], 'ours', {}],
	[ours, ['dist'], 'ours', { ADDRESS: '127.0.0.1:4011' }],
	['node', ['node_modules/next/dist/bin/next', 'start', '-p', '4012', '-H', '127.0.0.1'], 'next', {}],
	['node', ['build'], 'kit', { PORT: '4013', HOST: '127.0.0.1' }]
].map(([command, args, cwd, more]) =>
	spawn(command, args, { cwd: path.join(here, cwd), env: { ...env, ...more }, stdio: ['ignore', 'ignore', 'inherit'] })
);
const pages = (size) => ({
	'svelte-isr': `http://127.0.0.1:4011/${size}`,
	'Next.js': `http://127.0.0.1:4012/${size}`,
	SvelteKit: `http://127.0.0.1:4013/${size}`,
	// the same with content-visibility written by hand
	...(size === 'large' && {
		'Next.js, lazy layout': `http://127.0.0.1:4012/${size}-lazy`,
		'SvelteKit, lazy layout': `http://127.0.0.1:4013/${size}-lazy`
	})
});

const chrome = process.env.CHROME;
const { chromium } = createRequire(import.meta.url)(process.env.PLAYWRIGHT ?? 'playwright');
const browser = await chromium.launch({ headless: true, ...(chrome && { executablePath: chrome }) });
const median = (list) => list.toSorted((a, b) => a - b)[Math.floor(list.length / 2)];
const file = path.join(here, 'results.json');
const results = fs.existsSync(file) ? JSON.parse(fs.readFileSync(file)) : {};
try {
	for (const size of sizes) {
		const samples = {};
		for (const url of Object.values(pages(size))) {
			// twice, so that a kept page is ready
			for (let i = 0; i < 200; i++) if (await fetch(url).then((answer) => answer.text().then(() => answer.ok), () => false)) break; else await sleep(100);
			await fetch(url).then((answer) => answer.text());
		}
		await sleep(1000);
		for (let round = 0; round <= rounds; round++) {
			const turn = Object.entries(pages(size));
			for (const [name, url] of round % 2 ? turn.reverse() : turn) {
				const sample = await visit(url);
				// the first round warms up
				if (round) (samples[name] ??= []).push(sample);
			}
			console.log(size, 'round', round);
		}
		results[size] = Object.fromEntries(
			Object.entries(samples).map(([name, list]) => [
				name,
				Object.fromEntries(Object.keys(list[0]).map((key) => [key, Math.round(median(list.map((one) => one[key])) * 10) / 10]))
			])
		);
		console.table(results[size]);
		for (const [name, list] of Object.entries(samples)) {
			if (name === 'svelte-isr') continue;
			const wins = (key) => list.filter((one, i) => samples['svelte-isr'][i][key] < one[key]).length;
			console.log(`svelte-isr before ${name}: ready ${wins('readyMs')}/${rounds}, LCP ${wins('lcpMs')}/${rounds}, load ${wins('loadMs')}/${rounds}`);
		}
	}
	fs.writeFileSync(file, `${JSON.stringify(results, null, '\t')}\n`);
} finally {
	await browser.close();
	servers.forEach((server) => server.kill());
}

/** A phone on slow 4G: 1.6 Mbit/s, 150 ms, a processor four times slower. */
async function visit(url) {
	const context = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 2 });
	const page = await context.newPage();
	const wrong = [];
	page.on('pageerror', (error) => wrong.push(error.message));
	const session = await context.newCDPSession(page);
	await session.send('Network.enable');
	await session.send('Performance.enable');
	await session.send('Network.emulateNetworkConditions', { offline: false, latency: 150, downloadThroughput: 200_000, uploadThroughput: 94_000 });
	await session.send('Emulation.setCPUThrottlingRate', { rate: 4 });
	const types = new Map();
	const bytes = {};
	session.on('Network.responseReceived', ({ requestId, type }) => types.set(requestId, type));
	session.on('Network.loadingFinished', ({ requestId, encodedDataLength }) => {
		bytes[types.get(requestId)] = (bytes[types.get(requestId)] ?? 0) + encodedDataLength;
	});
	await page.addInitScript(() => {
		window.blocked = 0;
		new PerformanceObserver((list) => list.getEntries().forEach((task) => (window.blocked += Math.max(0, task.duration - 50)))).observe({ type: 'longtask', buffered: true });
		new PerformanceObserver((list) => (window.lcp = list.getEntries().at(-1).startTime)).observe({ type: 'largest-contentful-paint', buffered: true });
		const poll = setInterval(() => {
			document.querySelector('.search')?.click();
			if (document.querySelector('dialog')?.open) {
				window.ready = performance.now();
				document.querySelector('dialog').close();
				clearInterval(poll);
			}
		}, 20);
	});
	await page.goto(url, { waitUntil: 'load', timeout: 60_000 });
	await page.waitForFunction(() => window.ready, undefined, { timeout: 60_000 });
	await sleep(500);
	const seen = await page.evaluate(() => {
		const [navigation] = performance.getEntriesByType('navigation');
		return { lcpMs: window.lcp, readyMs: window.ready, loadMs: navigation.loadEventEnd, blockedMs: window.blocked };
	});
	await session.send('HeapProfiler.collectGarbage');
	const { metrics } = await session.send('Performance.getMetrics');
	const metric = (name) => metrics.find((one) => one.name === name).value;
	const kb = (type) => (bytes[type] ?? 0) / 1024;
	await context.close();
	if (wrong.length) throw new Error(`${url}: ${wrong.join('\n')}`);
	return {
		...seen,
		layoutMs: (metric('LayoutDuration') + metric('RecalcStyleDuration')) * 1000,
		htmlKB: kb('Document'),
		scriptKB: kb('Script'),
		totalKB: Object.keys(bytes).reduce((sum, type) => sum + kb(type), 0),
		heapMB: metric('JSHeapUsedSize') / 1048576,
		nodes: metric('Nodes')
	};
}
