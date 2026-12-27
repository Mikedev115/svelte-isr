import { hydrate } from 'svelte';

// Runs in pages with `export const islands = true`. The rest of such a page is
// plain HTML, and nothing here looks at it. The scripts are in <head>, so that in
// a long page a button works while the rest is still on its way.

const components = new Map();
const found = new WeakSet();
/** By name, the islands that are here before their script is. */
const asleep = new Map();
const waiting = [];

/** The script of each island calls this. */
export function wake(name, Component) {
	components.set(name, Component);
	const elements = asleep.get(name) ?? [];
	asleep.delete(name);
	elements.forEach(queue);
}

function queue(element) {
	if (waiting.push(element) === 1) soon();
}

/** One at a time, so that a click in between is not kept waiting. */
function soon() {
	const { port1, port2 } = new MessageChannel();
	port1.onmessage = () => {
		start(waiting[0]);
		waiting.shift();
		if (waiting.length) soon();
	};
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
const files = list ? JSON.parse(list.textContent) : {};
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

/**
 * Whether all of an island is here: something follows it, or the page has ended.
 * Only inside the page, because others may add to the end of <body> at any time.
 */
function whole(element) {
	if (document.readyState !== 'loading') return true;
	for (let node = element; node && node.id !== 'app'; node = node.parentNode) if (node.nextSibling) return true;
	return false;
}

/** Takes care of the islands that arrived since the last time. */
function look() {
	for (const element of document.getElementsByTagName('svelte-island')) {
		if (found.has(element)) continue;
		if (!whole(element)) break;
		found.add(element);
		const name = element.getAttribute('name');
		if (element.getAttribute('when') === 'visible') {
			// an island has no box, but what is in it does
			near.observe(element.firstElementChild);
		} else if (components.has(name)) {
			queue(element);
		} else {
			asleep.set(name, [...(asleep.get(name) ?? []), element]);
		}
	}
}

function arriving() {
	look();
	if (document.readyState === 'loading') requestAnimationFrame(arriving);
}
arriving();
// there are no frames in a tab that nobody looks at
document.addEventListener('DOMContentLoaded', look);
