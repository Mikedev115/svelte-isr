import fs from 'node:fs';
import path from 'node:path';
import { promisify } from 'node:util';
import zlib from 'node:zlib';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { mergeConfig } from 'vite';
import { dev } from './dev.js';

/**
 * Every `.svelte` file directly in `pages` is a page: a backend shows
 * `web/pages/Home.svelte` by answering with its props as JSON and the header
 * `x-svelte-page: Home`. A page downloads only its own scripts.
 *
 * This is a Vite config with two builds, `--mode client` for browsers and
 * `--mode server` for the server, and a development server.
 *
 * @param {object} [options]
 * @param {string} [options.backend] default `http://127.0.0.1:8080`
 * @param {string[]} [options.cache] paths of pages that are the same for everyone and
 *   are kept, such as `/product/{id}` or `/blog/{*rest}`. They never see cookies.
 * @param {string[]} [options.query] query parameters that change a kept page
 * @param {string[]} [options.headers] request headers that change a kept page
 * @param {string} [options.media] a folder for images and videos, to turn them on
 * @param {string} [options.template] an HTML file with `<!--head-->` and `<!--body-->`
 * @param {string} [options.pages] default `web/pages`
 * @param {object} [options.svelte] options for vite-plugin-svelte
 * @param {import('vite').UserConfig} [options.vite] anything else, used everywhere
 */
export function svelteIsr({
	backend = 'http://127.0.0.1:8080',
	cache = [],
	query = [],
	headers = [],
	media,
	template,
	pages = 'web/pages',
	svelte: options = {},
	vite = {}
} = {}) {
	const wrong = cache.find((path) => !/^(\/([^{}*:]*|\{\*?\w+\}))+$/.test(path));
	if (wrong !== undefined) {
		throw new Error(`cache: ${JSON.stringify(wrong)}: write paths like /product/{id} or /blog/{*rest}`);
	}
	const settings = { backend, cache, query, headers: headers.map((name) => name.toLowerCase()), media };
	return ({ mode, command, isPreview }) => {
		if (command === 'serve' && !isPreview) {
			const plugins = [svelte(options), dev({ ...settings, template, pages })];
			// The address of `svelte-isr start`. Vite's own `localhost` is only ::1 on
			// some computers, where a backend could not send photos to 127.0.0.1.
			const server = { host: '127.0.0.1', port: 3000 };
			return mergeConfig({ plugins, appType: 'custom', server }, vite);
		}
		const config = mode === 'server' ? server(pages, options, settings, template) : client(pages, options);
		return mergeConfig(config, vite);
	};
}

const PREFIX = 'virtual:svelte-isr/';

function client(pages, options) {
	const names = pageNames(pages);
	return {
		// a script for each page, which shares what it has in common with others
		plugins: [
			svelte(options),
			virtual((name) => [
				`import { start } from 'svelte-isr/client';`,
				`import Page from ${file(pages, name)};`,
				`start(Page);`
			]),
			compress()
		],
		build: {
			manifest: true,
			outDir: 'dist/client',
			modulePreload: { polyfill: false },
			rolldownOptions: { input: Object.fromEntries(names.map((name) => [name, PREFIX + name])) }
		}
	};
}

function server(pages, options, settings, template) {
	const names = pageNames(pages);
	return {
		plugins: [
			svelte({ ...options, emitCss: false }),
			virtual(() => [
				`import { serve } from 'svelte-isr/server';`,
				...names.map((name) => `import ${name} from ${file(pages, name)};`),
				`serve({ ${names.join(', ')} });`
			]),
			{
				name: 'svelte-isr:settings',
				generateBundle() {
					const emit = (fileName, source) => this.emitFile({ type: 'asset', fileName, source });
					emit('config.json', JSON.stringify(settings));
					if (template) emit('template.html', fs.readFileSync(template, 'utf8'));
				}
			}
		],
		// one script that needs nothing else, because Rust has no `import`
		ssr: { noExternal: true },
		publicDir: false,
		build: {
			ssr: true,
			outDir: 'dist/server',
			rolldownOptions: {
				input: `${PREFIX}server`,
				output: { format: 'iife', entryFileNames: 'server.js' }
			}
		}
	};
}

export function pageNames(pages) {
	const files = fs.readdirSync(pages).filter((name) => name.endsWith('.svelte'));
	const names = files.map((name) => name.slice(0, -'.svelte'.length));
	const wrong = names.find((name) => !/^[A-Z]\w*$/.test(name));
	if (wrong) {
		throw new Error(`${pages}/${wrong}.svelte: name pages like components, such as Home.svelte`);
	}
	if (!names.length) throw new Error(`there are no .svelte files in ${pages}`);
	return names;
}

/** With `/`, also on Windows, as Vite writes paths. */
export const file = (pages, name) =>
	JSON.stringify(path.resolve(pages, `${name}.svelte`).replaceAll('\\', '/'));

/** Serves the entries above, so that nobody has to write them. */
function virtual(lines) {
	return {
		name: 'svelte-isr:pages',
		resolveId: (id) => (id.startsWith(PREFIX) ? `\0${id}` : null),
		load: (id) =>
			id.startsWith(`\0${PREFIX}`) ? lines(id.slice(PREFIX.length + 1)).join('\n') : null
	};
}

/** Compresses scripts and styles once, at the highest level, while building. */
function compress() {
	const brotli = promisify(zlib.brotliCompress);
	const gzip = promisify(zlib.gzip);
	return {
		name: 'svelte-isr:compress',
		apply: 'build',
		async writeBundle({ dir }, bundle) {
			const files = Object.keys(bundle).filter((file) => /\.(js|css|svg)$/.test(file));
			await Promise.all(
				files.map(async (file) => {
					const source = path.join(dir, file);
					const data = await fs.promises.readFile(source);
					if (data.length < 1024) return;
					await fs.promises.writeFile(`${source}.br`, await brotli(data));
					await fs.promises.writeFile(`${source}.gz`, await gzip(data, { level: 9 }));
				})
			);
		}
	};
}
