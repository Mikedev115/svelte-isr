import { render } from 'svelte/server';

/** Lets Rust render these pages with `web.page(name, props)`. */
export function serve(pages) {
	globalThis.svelteBoxRender = (name, props) => {
		if (!Object.hasOwn(pages, name)) throw new Error(`there is no page "${name}"`);
		const { head, body } = render(pages[name], { props: JSON.parse(props) });
		return JSON.stringify([head, body]);
	};
}
