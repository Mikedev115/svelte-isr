#!/usr/bin/env node
import { spawn } from 'node:child_process';
import { binary } from './binary.js';
import { lookForUpdate } from './update.js';

const commands = {
	/** Shows changes as soon as a file is saved. */
	async dev() {
		const showUpdate = lookForUpdate();
		const { createServer } = await import('vite');
		const server = await createServer();
		await server.listen();
		server.printUrls();
		server.bindCLIShortcuts({ print: true });
		await showUpdate(5000);
	},

	/** Makes `dist/`. */
	async build() {
		const showUpdate = lookForUpdate();
		const { build } = await import('vite');
		await build({ mode: 'client' });
		await build({ mode: 'server' });
		await showUpdate();
	},

	/** Serves `dist/`, as on a real server. */
	async start(folder = 'dist') {
		const child = spawn(await binary(), [folder], { stdio: 'inherit' });
		for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => child.kill(signal));
		child.on('exit', (code) => process.exit(code ?? 1));
	},

	/** Prints where the server program is, to copy it into a container. */
	async path() {
		console.log(await binary());
	}
};

const [name, ...args] = process.argv.slice(2);
if (!Object.hasOwn(commands, name ?? '')) {
	console.log('svelte-isr dev | build | start [folder] | path');
	process.exit(name ? 1 : 0);
}
try {
	await commands[name](...args);
} catch (error) {
	console.error(`svelte-isr: ${error.message}`);
	process.exit(1);
}
