import { svelteIsr } from 'svelte-isr/vite';

export default svelteIsr({ backend: 'http://127.0.0.1:4010', cache: ['/{*rest}'] });
