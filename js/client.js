import { hydrate } from 'svelte';

/** Makes the server-rendered page interactive. */
export function start(pages) {
	const { page, props } = JSON.parse(document.getElementById('props').textContent);
	return hydrate(pages[page], { target: document.getElementById('app'), props });
}
