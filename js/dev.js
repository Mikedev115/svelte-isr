import { spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import { json as collect } from 'node:stream/consumers';
import { binary } from './binary.js';
import { islandPages, PREFIX } from './islands-plugin.js';
import { file, pageNames } from './vite.js';

const TEMPLATE = `<!doctype html>
<html>
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<!--head-->
</head>
<body>
<!--body-->
</body>
</html>
`;
// what the real server also takes out of an answer
const INSTRUCTIONS = ['x-isr-expire', 'x-isr-refresh', 'x-isr-tags', 'x-isr-revalidate'];

/**
 * Does in Vite what the real server does, so that saving a file updates the page
 * at once. Nothing is kept here: every request asks the backend.
 */
export function dev({ backend = '', cache, query, headers: shared, media, mediaOff, template, pages, found }) {
	backend = new URL(process.env.BACKEND || backend);
	const kept = cache.map((path) => {
		const parts = path.split(/(\{\*?\w+\})/).map((part) => {
			if (part.startsWith('{*')) return '.+';
			return part.startsWith('{') ? '[^/]+' : part.replace(/[.+?^$()[\]\\|]/g, '\\$&');
		});
		return new RegExp(`^${parts.join('')}$`);
	});

	/** The request as the backend will see it. */
	function forward(request) {
		const url = new URL(request.originalUrl ?? request.url, 'http://localhost');
		let headers = { ...request.headers };
		if (/^(GET|HEAD)$/.test(request.method) && kept.some((path) => path.test(url.pathname))) {
			// everyone gets the same page, so nobody's cookies may be in it
			headers = Object.fromEntries(shared.filter((name) => name in headers).map((name) => [name, headers[name]]));
			for (const name of [...url.searchParams.keys()]) {
				if (!query.includes(name)) url.searchParams.delete(name);
			}
		} else {
			headers['x-forwarded-for'] = request.socket.remoteAddress;
			headers['x-forwarded-proto'] = 'http';
			headers['x-forwarded-host'] = request.headers.host;
		}
		delete headers['accept-encoding'];
		return {
			host: backend.hostname,
			port: backend.port || 80,
			method: request.method,
			path: url.pathname + url.search,
			headers
		};
	}

	return {
		name: 'svelte-isr:dev',
		resolveId: (id) => (id.startsWith(PREFIX) ? `\0${id}` : null),
		load(id) {
			const [, kind, name] = /^\0virtual:svelte-isr\/(client|server)\/(\w+)$/.exec(id) ?? [];
			if (!kind) return;
			const page = `import Page from ${file(pages, name)};`;
			const quiet = islandPages(pages, [name]).length > 0;
			if (kind === 'server') {
				return `import { show } from 'svelte-isr/server'; ${page}
					export default (props) => show(Page, props, ${quiet});`;
			}
			if (!quiet) return `import { start } from 'svelte-isr/client'; ${page} start(Page);`;
			// The page is only here for its styles. It is not alive, so nothing in it
			// can be replaced by a newer version.
			return `import 'svelte-isr/islands'; ${page}
				import.meta.hot?.on('vite:beforeUpdate', ({ updates }) => {
					if (updates.some(({ type }) => type === 'js-update')) location.reload();
				});`;
		},

		configureServer(vite) {
			const native = media && lazy(() => startMedia(media, mediaOff, vite));

			async function render(answer, request, response) {
				const name = answer.headers['x-svelte-page'];
				if (!pageNames(pages).includes(name)) {
					throw new Error(`x-svelte-page: there is no ${pages}/${name}.svelte`);
				}
				let props = {};
				if (request.method !== 'HEAD') {
					props = await collect(answer).catch((error) => {
						throw new Error(`the backend's answer for ${name} is not JSON: ${error.message}`);
					});
				}
				if (native) props = await findMedia(props, native);

				const { default: page } = await vite.ssrLoadModule(`${PREFIX}server/${name}`);
				const [head, body, islands] = page(props);
				const url = (id) => encodeURI(`/@id/__x00__${id}`);
				const quiet = islandPages(pages, [name]).length > 0;
				const wanted = (kind) => islands.filter(([, when]) => when === kind).map(([name]) => [name, url(found.get(name))]);
				const data = JSON.stringify(quiet ? Object.fromEntries(wanted('visible')) : props).replaceAll('<', '\\u003c');
				const scripts = [url(`${PREFIX}client/${name}`), ...wanted('load').map(([, file]) => file)];
				const lang = /^[a-z0-9-]+$/i.exec(answer.headers['content-language'] ?? '')?.[0];
				const html = (template ? fs.readFileSync(template, 'utf8') : TEMPLATE)
					.replace(/<html\b[^>]*/i, (tag) =>
						lang ? `${tag.replace(/\slang=("[^"]*"|'[^']*'|\S+)/i, '')} lang="${lang}"` : tag
					)
					.replace('<!--head-->', () => head)
					.replace(
						'<!--body-->',
						() =>
							`<div id="app">${body}</div><script type="application/json" id="${quiet ? 'islands' : 'props'}">${data}</script>` +
							scripts.map((src) => `<script type="module" src="${src}"></script>`).join('')
					);

				const headers = { ...answer.headers };
				for (const name of ['x-svelte-page', 'content-length', 'transfer-encoding', 'etag', 'connection']) {
					delete headers[name];
				}
				headers['content-type'] = 'text/html; charset=utf-8';
				response.writeHead(answer.statusCode, headers);
				response.end(await vite.transformIndexHtml(request.originalUrl, html));
			}

			// a live connection of the app, not the one that Vite uses for itself
			vite.httpServer?.on('upgrade', (request, socket, head) => {
				if (/^vite-(hmr|ping)$/.test(request.headers['sec-websocket-protocol'] ?? '')) return;
				const asked = http.request(forward(request));
				asked.on('upgrade', (answer, backend, first) => {
					const lines = [`HTTP/1.1 101 Switching Protocols`];
					for (let i = 0; i < answer.rawHeaders.length; i += 2) {
						lines.push(`${answer.rawHeaders[i]}: ${answer.rawHeaders[i + 1]}`);
					}
					socket.write(`${lines.join('\r\n')}\r\n\r\n`);
					if (first.length) socket.write(first);
					if (head.length) backend.write(head);
					backend.pipe(socket).pipe(backend);
					backend.on('error', () => socket.destroy());
					socket.on('error', () => backend.destroy());
				});
				asked.on('response', () => socket.destroy());
				asked.on('error', () => socket.destroy());
				asked.end();
			});

			// after Vite's own, so this gets what Vite does not know
			return () =>
				vite.middlewares.use(async (request, response, next) => {
					let options = forward(request);
					if (native && /^\/(media|_isr)\//.test(request.originalUrl)) {
						try {
							options = { ...options, host: '127.0.0.1', port: await native() };
						} catch (error) {
							return next(error);
						}
					}
					const asked = http.request(options, async (answer) => {
						for (const name of INSTRUCTIONS) delete answer.headers[name];
						try {
							if (answer.headers['x-svelte-page']) return await render(answer, request, response);
							response.writeHead(answer.statusCode, answer.headers);
							answer.pipe(response);
						} catch (error) {
							vite.ssrFixStacktrace(error);
							next(error);
						}
					});
					asked.on('error', (error) => {
						if (response.headersSent) return response.destroy();
						next(new Error(`no answer from the backend at ${backend.origin}, is it running? (${error.code ?? error.message})`));
					});
					response.on('close', () => asked.destroy());
					request.pipe(asked);
				});
		}
	};
}

function lazy(start) {
	let result;
	return () => (result ??= start().catch((error) => ((result = undefined), Promise.reject(error))));
}

/** Images and videos need the real program. It starts when they are first used. */
async function startMedia(folder, off, vite) {
	const port = await new Promise((resolve) => {
		const server = net.createServer().listen(0, '127.0.0.1', () => {
			const { port } = server.address();
			server.close(() => resolve(port));
		});
	});
	const child = spawn(await binary(), [], {
		stdio: ['ignore', 'ignore', 'inherit'],
		env: {
			...process.env,
			ADDRESS: `127.0.0.1:${port}`,
			MEDIA_DIR: process.env.MEDIA_DIR || folder,
			MEDIA_OFF: process.env.MEDIA_OFF || off.join(),
			SVELTE_ISR_MEDIA_ONLY: '1',
			// this port is for this machine only, but findMedia below needs one
			SVELTE_ISR_TOKEN: process.env.SVELTE_ISR_TOKEN || 'dev'
		}
	});
	const stop = () => child.kill();
	process.once('exit', stop);
	vite.httpServer?.once('close', stop);

	for (let tries = 0; tries < 100 && child.exitCode === null; tries++) {
		const open = await new Promise((resolve) => {
			const socket = net.connect(port, '127.0.0.1', () => (socket.destroy(), resolve(true)));
			socket.on('error', () => resolve(false));
		});
		if (open) return port;
		await new Promise((resolve) => setTimeout(resolve, 100));
	}
	throw new Error('the media part of svelte-isr did not start, see above');
}

/** Replaces each `"media:<id>"` with what `<Image>` and `<Video>` need. */
async function findMedia(value, native) {
	if (typeof value === 'string' && /^media:[0-9a-f]{32}$/.test(value)) {
		const headers = { authorization: `Bearer ${process.env.SVELTE_ISR_TOKEN || 'dev'}` };
		const url = `http://127.0.0.1:${await native()}/_isr/media/${value.slice('media:'.length)}`;
		const answer = await fetch(url, { headers });
		return answer.ok ? answer.json() : null;
	}
	if (Array.isArray(value)) return Promise.all(value.map((item) => findMedia(item, native)));
	if (value && typeof value === 'object') {
		const entries = Object.entries(value).map(async ([key, item]) => [key, await findMedia(item, native)]);
		return Object.fromEntries(await Promise.all(entries));
	}
	return value;
}
