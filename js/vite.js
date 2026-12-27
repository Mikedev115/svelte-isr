import fs from 'node:fs';
import path from 'node:path';
import { promisify } from 'node:util';
import zlib from 'node:zlib';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { build, mergeConfig } from 'vite';
import { dev } from './dev.js';
import { islandPages, islands, PREFIX } from './islands-plugin.js';
import { addLocales } from './locales.js';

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
 * @param {('video' | 'avif' | 'av1')[]} [options.mediaOff] what not to do with them:
 *   take videos, make AVIF from photos, or make AV1 from videos
 * @param {string} [options.cacheDir] a folder for a copy of the kept pages, for when
 *   the server starts again while the backend is down
 * @param {string[]} [options.locales] languages for `toLocaleString` and `Intl` on the
 *   server, besides those that are written in the code, such as `th-TH`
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
	mediaOff = [],
	cacheDir,
	locales = [],
	template,
	pages = 'web/pages',
	svelte: options = {},
	vite = {}
} = {}) {
	const wrong = cache.find((path) => !/^(\/([^{}*:]*|\{\*?\w+\}))+$/.test(path));
	if (wrong !== undefined) {
		throw new Error(`cache: ${JSON.stringify(wrong)}: write paths like /product/{id} or /blog/{*rest}`);
	}
	const unknown = mediaOff.find((name) => !['video', 'avif', 'av1'].includes(name));
	if (unknown !== undefined) {
		throw new Error(`mediaOff: ${JSON.stringify(unknown)}: write 'video', 'avif' or 'av1'`);
	}
	// only tells other tools which Svelte this is, at the price of one more request
	options = { ...options, compilerOptions: { discloseVersion: false, ...options.compilerOptions } };
	const settings = {
		backend,
		cache,
		query,
		headers: headers.map((name) => name.toLowerCase()),
		media,
		mediaOff,
		cacheDir
	};
	return async ({ mode, command, isPreview }) => {
		if (command === 'serve' && !isPreview) {
			const found = new Map();
			const plugins = [
				svelte(options),
				islands((name, id) => found.set(name, id)),
				dev({ ...settings, template, pages, found })
			];
			// The address of `svelte-isr start`. Vite's own `localhost` is only ::1 on
			// some computers, where a backend could not send photos to 127.0.0.1.
			const server = { host: '127.0.0.1', port: 3000 };
			// so that it shares one Svelte with the pages
			const ssr = { noExternal: ['svelte-isr'] };
			return mergeConfig({ plugins, appType: 'custom', server, ssr }, vite);
		}
		if (mode !== 'server') return mergeConfig(await client(pages, options, vite), vite);
		const config = mergeConfig(server(pages, options, settings, template, locales), vite);
		// the client build has them, and the server program looks for them there
		return { ...config, publicDir: false };
	};
}

async function client(pages, options, vite) {
	const names = pageNames(pages);
	const quiet = islandPages(pages, names);
	const input = {};
	for (const name of names) if (!quiet.includes(name)) input[name] = PREFIX + name;
	const found = new Map();
	let still = [];
	if (quiet.length) {
		still = await styles(pages, quiet, options, vite, found);
		input.islands = `${PREFIX}islands`;
		for (const [name, id] of found) input[`island-${name}`] = id;
	}
	return {
		// a script for each page, which shares what it has in common with others
		plugins: [
			svelte(options),
			islands(),
			virtual((name) => {
				if (name === 'islands') return [`import 'svelte-isr/islands';`];
				return [
					`import { start } from 'svelte-isr/client';`,
					`import Page from ${file(pages, name)};`,
					`start(Page);`
				];
			}),
			{
				name: 'svelte-isr:styles',
				generateBundle(_, bundle) {
					for (const { fileName, source } of still) {
						if (!bundle[fileName]) this.emitFile({ type: 'asset', fileName, source });
					}
				}
			},
			compress()
		],
		build: {
			manifest: true,
			outDir: 'dist/client',
			modulePreload: { polyfill: false },
			rolldownOptions: {
				input,
				output: {
					// what several pages need of Svelte is one file, not many tiny ones
					codeSplitting: {
						groups: [
							{ name: 'svelte', test: /[\\/](svelte[\\/]src|svelte-isr[\\/]js)[\\/].+\.js$/, minShareCount: 2 }
						]
					}
				}
			}
		}
	};
}

/**
 * Pages with islands need the styles and images of everything in them, but the
 * scripts of the islands only. So those pages are built once more on their own, and
 * the scripts that come out are thrown away.
 */
async function styles(pages, names, options, vite, found) {
	const config = {
		configFile: false,
		logLevel: 'warn',
		mode: 'client',
		plugins: [
			svelte(options),
			islands((name, id) => found.set(name, id)),
			virtual((name) => [`import Page from ${file(pages, name)};`, `globalThis.svelteIsrPage = Page;`])
		],
		build: {
			manifest: '.vite/styles.json',
			modulePreload: { polyfill: false },
			rolldownOptions: { input: Object.fromEntries(names.map((name) => [name, PREFIX + name])) }
		}
	};
	const whole = mergeConfig(config, vite);
	const { output } = await build({ ...whole, publicDir: false, build: { ...whole.build, write: false } });
	return output.filter(({ type }) => type === 'asset');
}

function server(pages, options, settings, template, locales) {
	const names = pageNames(pages);
	return {
		plugins: [
			// the styles come from the client build, the server only needs their class names
			svelte({ ...options, emitCss: true }),
			islands(),
			virtual(() => [
				// first, because a page may format something while it loads
				`import 'svelte-isr/intl';`,
				`import { serve } from 'svelte-isr/server';`,
				...names.map((name) => `import ${name} from ${file(pages, name)};`),
				`serve({ ${names.join(', ')} }, ${JSON.stringify(islandPages(pages, names))});`
			]),
			addLocales(locales, template),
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
		load(id) {
			const name = id.startsWith(`\0${PREFIX}`) && id.slice(PREFIX.length + 1);
			// those two are for islands-plugin.js
			return name && !/^(island|wake)\//.test(name) ? lines(name).join('\n') : null;
		}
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
