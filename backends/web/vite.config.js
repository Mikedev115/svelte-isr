import { svelteIsr } from 'svelte-isr/vite';

export default svelteIsr({
	backend: 'http://127.0.0.1:8080',
	cache: ['/', '/product/{id}'],
	media: 'media',
	template: 'web/app.html'
});
