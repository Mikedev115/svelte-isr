import { svelte } from '@sveltejs/vite-plugin-svelte';
import { mergeConfig } from 'vite';

/**
 * A Vite config with two builds: `--mode client` for browsers and
 * `--mode server` for the engine inside Rust.
 *
 * @param {object} [options]
 * @param {string} [options.client] entry that calls `start`
 * @param {string} [options.server] entry that calls `serve`
 * @param {object} [options.svelte] options for vite-plugin-svelte
 * @param {import('vite').UserConfig} [options.vite] anything else, used in both builds
 */
export function box({
	client = 'web/client.js',
	server = 'web/server.js',
	svelte: options = {},
	vite = {}
} = {}) {
	return ({ mode }) =>
		mergeConfig(
			mode === 'server'
				? {
						plugins: [svelte({ ...options, emitCss: false })],
						// one script that needs nothing else, because Rust has no `import`
						ssr: { noExternal: true },
						build: {
							ssr: server,
							outDir: 'dist/server',
							rolldownOptions: { output: { format: 'iife', entryFileNames: 'server.js' } }
						}
					}
				: {
						plugins: [svelte(options)],
						build: {
							manifest: 'manifest.json',
							outDir: 'dist/client',
							rolldownOptions: { input: client }
						}
					},
			vite
		);
}
