// The JavaScript a browser downloads for the same small component.
// npm install && node run.js
import fs from 'node:fs';
import { gzipSync } from 'node:zlib';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import react from '@vitejs/plugin-react';
import vue from '@vitejs/plugin-vue';
import { build } from 'vite';

const plugins = { svelte: svelte({ configFile: false }), vue: vue(), react: react() };
const results = [];
for (const [name, plugin] of Object.entries(plugins)) {
	const input = `${name}/main.${name === 'react' ? 'jsx' : 'js'}`;
	const { output } = await build({
		configFile: false,
		logLevel: 'error',
		plugins: [plugin],
		build: { write: false, rolldownOptions: { input } }
	});
	const code = output.map((file) => (file.type === 'chunk' ? file.code : '')).join('');
	const { version } = JSON.parse(fs.readFileSync(`node_modules/${name}/package.json`, 'utf8'));
	results.push({ name, version, bytes: gzipSync(code, { level: 9 }).length });
}
console.table(results);
fs.writeFileSync('results.json', JSON.stringify(results, null, '\t') + '\n');
