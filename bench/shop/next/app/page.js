import Shop from './shop.js';

export const revalidate = 5;

export default async function Page() {
	const answer = await fetch('http://127.0.0.1:4000/products');
	if (!answer.ok) throw new Error('database');
	return <Shop products={await answer.json()} />;
}
