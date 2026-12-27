import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

export const PREFIX = 'virtual:svelte-isr/';

/** The pages that say `export const islands = true` in `<script module>`. */
export const islandPages = (pages, names) =>
	names.filter((name) =>
		/^\s*export\s+const\s+islands\s*=\s*true\b/m.test(fs.readFileSync(path.join(pages, `${name}.svelte`), 'utf8'))
	);

/**
 * Makes `import Cart from './Cart.svelte?island'` work. On the server it marks the
 * place in the page. For the browser there is a script that wakes that place.
 *
 * @param {(name: string, id: string) => void} [found] told about each island and its script
 */
export function islands(found) {
	let root;
	const key = (file) => {
		const hash = createHash('sha256').update(path.relative(root, file).replaceAll('\\', '/'));
		return `${path.basename(file, '.svelte')}-${hash.digest('hex').slice(0, 8)}`;
	};
	return {
		name: 'svelte-isr:islands',
		enforce: 'pre',
		configResolved: (config) => void (root = config.root),

		async resolveId(id, importer, options) {
			const [, source, when = 'load'] = /^(.+\.svelte)\?island(?:=(.*))?$/.exec(id) ?? [];
			if (!source) return null;
			if (when !== 'load' && when !== 'visible') {
				throw new Error(`${id}: write ?island or ?island=visible`);
			}
			const file = await this.resolve(source, importer, { skipSelf: true });
			if (!file) return null;
			// without `.svelte`, or the Svelte compiler would take it for a component, and
			// without the first `/` of Linux and macOS: Vite makes one of two in a URL
			const base = file.id.replace(/\.svelte$/, '').replace(/^\//, '');
			found?.(key(file.id), `${PREFIX}wake/${base}`);
			// in the browser it is an ordinary component
			return options?.ssr ? `\0${PREFIX}island/${when}/${base}` : file;
		},

		load(id) {
			const [, kind, when, base] = /^\0virtual:svelte-isr\/(island|wake)\/(?:(load|visible)\/)?(.+)$/.exec(id) ?? [];
			if (!kind) return null;
			const file = `${/^[a-z]:/i.test(base) ? '' : '/'}${base}.svelte`;
			const component = JSON.stringify(file);
			const name = JSON.stringify(key(file));
			if (kind === 'wake') {
				return `import Component from ${component};
					import { wake } from 'svelte-isr/islands';
					wake(${name}, Component);`;
			}
			return `import Component from ${component};
				import { island } from 'svelte-isr/server';
				export default island(Component, ${name}, '${when}');`;
		}
	};
}
