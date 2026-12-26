import http from 'node:http';
import { doc } from '../doc.js';

http
	.createServer((request, response) => {
		const [, size] = request.url.split('/');
		const found = doc(size);
		if (!found) return response.writeHead(404).end();
		response.writeHead(200, { 'content-type': 'application/json', 'x-svelte-page': 'Doc' });
		response.end(JSON.stringify({ doc: found }));
	})
	.listen(4010, '127.0.0.1');
