import { render } from 'svelte/server';

/** The page that is being rendered, if only its islands get scripts. */
let page;

/** Renders one page to `[head, body, islands]`. */
export function show(Page, props, islands) {
	page = islands ? { used: new Set(), inside: false } : undefined;
	try {
		const { head, body } = render(Page, { props });
		return islands ? [head, tidy(body), [...page.used].map((used) => used.split(' '))] : [head, body, []];
	} finally {
		page = undefined;
	}
}

/** Lets Rust render these pages with `web.page(name, props)`. */
export function serve(pages, islands) {
	globalThis.svelteIsrRender = (name, props) => {
		if (!Object.hasOwn(pages, name)) throw new Error(`there is no page "${name}"`);
		return JSON.stringify(show(pages[name], JSON.parse(props), islands.includes(name)));
	};
}

/**
 * What `import Cart from './Cart.svelte?island'` gives on the server. In a page
 * that is interactive as a whole, and inside another island, it is just `Cart`.
 */
export function island(Component, name, when) {
	return (renderer, props) => {
		if (!page || page.inside) return Component(renderer, props);
		if (typeof renderer.push !== 'function') throw new Error('islands need a newer version of svelte');
		const data = pack(props, name.replace(/-\w+$/, ''));
		page.used.add(`${name} ${when}`);
		page.inside = true;
		try {
			// no box of its own, so that the layout does not notice it
			renderer.push(`<svelte-island name="${name}" when="${when}" style="display:contents"><!--[-->`);
			Component(renderer, props);
			renderer.push(`<!--]--><script type="application/json">${data}</script></svelte-island>`);
		} finally {
			page.inside = false;
		}
	};
}

/** Svelte's marks are for the browser part of Svelte, which only islands have. */
const tidy = (body) =>
	body.replace(/<svelte-island [^]*?<\/svelte-island>|<!--(?:\[[-!\d]*|\])?-->/g, (part) =>
		part.startsWith('<!--') ? '' : part
	);

/** The props as JSON, or an error that says which one cannot be. */
function pack(props, name) {
	const check = (value, path) => {
		const wrong = (what) => {
			throw new Error(`the island ${name}: ${path} is ${what}, but the browser gets the props as JSON`);
		};
		if (typeof value === 'function') {
			wrong(path === 'children' ? 'content between its tags' : 'a function or a snippet');
		}
		if (typeof value === 'symbol' || typeof value === 'bigint') wrong(`a ${typeof value}`);
		if (typeof value === 'number' && !Number.isFinite(value)) wrong(String(value));
		if (typeof value !== 'object' || value === null) return;
		if (Array.isArray(value)) return value.forEach((item, i) => check(item, `${path}[${i}]`));
		const prototype = Object.getPrototypeOf(value);
		if (prototype !== null && Object.getPrototypeOf(prototype) !== null) {
			wrong(`a ${prototype.constructor?.name ?? 'special object'}`);
		}
		for (const key of Object.keys(value)) check(value[key], `${path}.${key}`);
	};
	const plain = {};
	for (const key of Object.keys(props)) {
		// Svelte's own
		if (key.startsWith('$$')) continue;
		if (Object.getOwnPropertyDescriptor(props, key).set) {
			throw new Error(`the island ${name}: bind:${key} does not work, nobody outside an island listens`);
		}
		check(props[key], key);
		plain[key] = props[key];
	}
	return JSON.stringify(plain).replaceAll('<', '\\u003c');
}
