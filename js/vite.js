import fs from 'node:fs';
import path from 'node:path';
import { promisify } from 'node:util';
import zlib from 'node:zlib';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { mergeConfig } from 'vite';

/**
 * Every `.svelte` file directly in `pages` is a page: `web/pages/Home.svelte`
 * is `web.page("Home", props)` in Rust. A page downloads only its own scripts.
 *
 * This is a Vite config with two builds: `--mode client` for browsers and
 * `--mode server` for the engine inside Rust.
 *
 * @param {object} [options]
 * @param {string} [options.pages] default `web/pages`
 * @param {object} [options.svelte] options for vite-plugin-svelte
 * @param {import('vite').UserConfig} [options.vite] anything else, used in both builds
 */
export function svelteIsr({ pages = 'web/pages', svelte: options = {}, vite = {} } = {}) {
	return ({ mode }) => mergeConfig(mode === 'server' ? server(pages, options) : client(pages, options), vite);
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
			manifest: 'manifest.json',
			outDir: 'dist/client',
			modulePreload: { polyfill: false },
			rolldownOptions: { input: Object.fromEntries(names.map((name) => [name, PREFIX + name])) }
		}
	};
}

function server(pages, options) {
	const names = pageNames(pages);
	return {
		plugins: [
			svelte({ ...options, emitCss: false }),
			virtual(() => [
				`import { serve } from 'svelte-isr/server';`,
				...names.map((name) => `import ${name} from ${file(pages, name)};`),
				`serve({ ${names.join(', ')} });`
			])
		],
		// one script that needs nothing else, because Rust has no `import`
		ssr: { noExternal: true },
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

function pageNames(pages) {
	const files = fs.readdirSync(pages).filter((name) => name.endsWith('.svelte'));
	const names = files.map((name) => name.slice(0, -'.svelte'.length));
	const wrong = names.find((name) => !/^[A-Z]\w*$/.test(name));
	if (wrong) {
		throw new Error(`${pages}/${wrong}.svelte: name pages like components, such as Home.svelte`);
	}
	if (!names.length) throw new Error(`there are no .svelte files in ${pages}`);
	return names;
}

const file = (pages, name) => JSON.stringify(path.resolve(pages, `${name}.svelte`));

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
			const files = Object.keys(bundle).filter((file) => /\.(js|css|svg|json)$/.test(file));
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
