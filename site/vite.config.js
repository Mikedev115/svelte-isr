import { svelte } from '@sveltejs/vite-plugin-svelte';

export default {
	plugins: [svelte()],
	// relative links, so that the site works in any folder
	base: './',
	publicDir: 'static',
	build: {
		manifest: 'manifest.json',
		rolldownOptions: { input: 'src/client.js' }
	}
};
