import { hydrate } from 'svelte';

/** Makes the server-rendered page interactive. */
export function start(Page) {
	const props = JSON.parse(document.getElementById('props').textContent);
	hydrate(Page, { target: document.getElementById('app'), props });
}
