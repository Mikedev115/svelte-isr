import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { gunzipSync } from 'node:zlib';

const { version } = JSON.parse(fs.readFileSync(new URL('../package.json', import.meta.url), 'utf8'));
const RELEASES = 'https://github.com/Mikedev115/svelte-isr/releases/download';

/**
 * The path of the server program for this computer. Downloads it the first time.
 * `SVELTE_ISR_BIN` names another one, such as one you compiled.
 */
export async function binary() {
	if (process.env.SVELTE_ISR_BIN) return process.env.SVELTE_ISR_BIN;
	const extension = process.platform === 'win32' ? '.exe' : '';
	const name = `svelte-isr-${process.platform}-${process.arch}${extension}`;
	const folder = path.join(os.homedir(), '.cache', 'svelte-isr', version);
	const file = path.join(folder, name);
	if (fs.existsSync(file)) return file;

	const url = `${RELEASES}/v${version}/${name}.gz`;
	console.log(`downloading ${url}`);
	const answer = await fetch(url).catch((error) => ({ statusText: error.cause?.message ?? error.message }));
	if (!answer.ok) {
		throw new Error(
			`could not download the server for ${process.platform} ${process.arch} (${answer.status ?? ''} ${answer.statusText})\n` +
				'compile it instead, which needs Rust, and set SVELTE_ISR_BIN to the result:\n' +
				'  cargo install --git https://github.com/Mikedev115/svelte-isr --features server'
		);
	}
	fs.mkdirSync(folder, { recursive: true });
	// complete or not there at all, also when two of these run at once
	const part = `${file}.${process.pid}`;
	fs.writeFileSync(part, gunzipSync(Buffer.from(await answer.arrayBuffer())), { mode: 0o755 });
	fs.renameSync(part, file);
	return file;
}
