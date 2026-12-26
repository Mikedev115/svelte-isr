import { createHash } from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const REPOSITORY = 'https://github.com/Mikedev115/svelte-isr';
const DAY = 24 * 60 * 60 * 1000;
const { version } = JSON.parse(fs.readFileSync(new URL('../package.json', import.meta.url), 'utf8'));

/**
 * Asks GitHub for the newest release, at most once a day in each project. Nothing is
 * sent along, nothing is installed, and when it does not work, nothing is said.
 *
 * @returns {(patience?: number) => Promise<void>} shows what was found, and waits so many
 *   milliseconds for an answer that is not there yet
 */
export function lookForUpdate() {
	if (!wanted(process.env, process.stdout.isTTY && process.stderr.isTTY)) return async () => {};
	const stop = new AbortController();
	const found = look({ signal: stop.signal }).catch(() => null);
	return async (patience = 0) => {
		const timer = setTimeout(() => stop.abort(), patience);
		const text = await found;
		clearTimeout(timer);
		if (text) console.error(text);
	};
}

/** Only where somebody can read it and act on it. */
export const wanted = (env, terminal) =>
	!!terminal && !('NO_UPDATE_NOTIFIER' in env) && (!env.CI || env.CI === 'false') && env.NODE_ENV !== 'test';

/** The notice, or `null` when there is nothing to say. */
export async function look({
	signal,
	current = version,
	latest = `${REPOSITORY}/releases/latest`,
	project = process.cwd(),
	folder = path.join(os.homedir(), '.cache', 'svelte-isr', 'updates'),
	agent = process.env.npm_config_user_agent,
	now = Date.now()
} = {}) {
	const name = createHash('sha256').update(project).digest('hex').slice(0, 16);
	const file = path.join(folder, name);
	const checked = fs.statSync(file, { throwIfNoEntry: false })?.mtimeMs;
	// also when the clock was wrong before
	if (checked !== undefined && Math.abs(now - checked) < DAY) return null;

	// the page of the newest release, where this address leads. Unlike the API, it has
	// no limit that everyone in one office shares.
	const answer = await fetch(latest, { method: 'HEAD', redirect: 'manual', signal });
	const newest = /\/releases\/tag\/v(\d+\.\d+\.\d+)$/.exec(answer.headers.get('location') ?? '')?.[1];
	if (!newest) return null;
	fs.mkdirSync(folder, { recursive: true });
	fs.writeFileSync(file, '');
	fs.utimesSync(file, now / 1000, now / 1000);
	if (!isNewer(newest, current)) return null;

	const tool = /^(pnpm|yarn|bun)\//.exec(agent ?? '')?.[1];
	const lines = [
		'',
		`svelte-isr ${newest} is available, this is ${current}. What changed: ${REPOSITORY}/releases/tag/v${newest}`,
		`  ${tool ? `${tool} add` : 'npm install'} -D ${REPOSITORY}/archive/refs/tags/v${newest}.tar.gz`
	];
	// both halves must have the same version
	const cargo = path.join(project, 'Cargo.toml');
	if (fs.existsSync(cargo) && /^\s*svelte-isr\s*=/m.test(fs.readFileSync(cargo, 'utf8'))) {
		lines.push('  cargo update -p svelte-isr');
	}
	return lines.join('\n');
}

export function isNewer(one, other) {
	const numbers = (version) => version.split(/[.+-]/, 3).map(Number);
	const [a, b] = [numbers(one), numbers(other)];
	const differs = a.findIndex((number, i) => number !== b[i]);
	return differs >= 0 && a[differs] > b[differs];
}
