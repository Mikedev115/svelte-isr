import { svelteIsr } from 'svelte-isr/vite';

export default svelteIsr({
	backend: 'http://127.0.0.1:8080',
	cache: ['/'] // หน้าที่ทุกคนเห็นเหมือนกัน เก็บไว้แจกได้
});
