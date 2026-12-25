import { error } from '@sveltejs/kit';

export async function load() {
	const answer = await fetch('http://127.0.0.1:4000/products');
	if (!answer.ok) error(502, 'database');
	return { products: await answer.json() };
}
