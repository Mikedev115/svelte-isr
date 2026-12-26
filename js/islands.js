import { hydrate } from 'svelte';

// Runs in pages with `export const islands = true`. The rest of such a page is
// plain HTML, and nothing here looks at it.

const components = new Map();
const waiting = [];

/** The script of each island calls this. */
export function wake(name, Component) {
	components.set(name, Component);
	waiting.push(...document.querySelectorAll(`svelte-island[name="${name}"][when="load"]`));
	if (waiting.length) next();
}

/** One at a time, so that a click in between is not kept waiting. */
function next() {
	const element = waiting.shift();
	if (!element) return;
	start(element);
	const { port1, port2 } = new MessageChannel();
	port1.onmessage = next;
	port2.postMessage(0);
}

function start(element) {
	try {
		const props = JSON.parse(element.lastElementChild.textContent);
		hydrate(components.get(element.getAttribute('name')), { target: element, props });
	} catch (error) {
		// the other islands do not depend on this one
		reportError(error);
	}
}

// the scripts of those that wait until they are near the screen
const list = document.getElementById('islands');
if (list) {
	const files = JSON.parse(list.textContent);
	const near = new IntersectionObserver(
		(entries) => {
			for (const { isIntersecting, target } of entries) {
				if (!isIntersecting) continue;
				near.unobserve(target);
				const element = target.closest('svelte-island');
				import(/* @vite-ignore */ files[element.getAttribute('name')]).then(() => start(element), reportError);
			}
		},
		{ rootMargin: '300px' }
	);
	for (const element of document.querySelectorAll('svelte-island[when="visible"]')) {
		// an island has no box, but what is in it does
		near.observe(element.firstElementChild);
	}
}
