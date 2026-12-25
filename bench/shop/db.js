// A slow database that all three shops share: 100 ms per query.
import http from 'node:http';

const names = ['ลาเต้', 'มอคค่า', 'เอสเปรสโซ', 'คาปูชิโน', 'อเมริกาโน', 'แฟลตไวท์', 'ดริป', 'โคลด์บรูว์', 'ชาไทย', 'ชาเขียว', 'โกโก้', 'นมสด'];
const products = names.map((name, i) => ({ id: i + 1, name, price: 60 + i * 5 }));
let queries = 0;
let up = true;

http
	.createServer((request, response) => {
		const url = new URL(request.url, 'http://db');
		const send = (status, body) => {
			response.writeHead(status, { 'content-type': 'application/json' });
			response.end(JSON.stringify(body));
		};
		if (url.pathname === '/products') {
			queries++;
			return setTimeout(() => (up ? send(200, products) : send(503, { error: 'down' })), 100);
		}
		if (url.pathname === '/queries') return send(200, queries);
		if (url.pathname === '/up') up = url.searchParams.get('is') === 'true';
		if (url.pathname === '/price') products[0].price = Number(url.searchParams.get('is'));
		send(200, {});
	})
	.listen(4000);
