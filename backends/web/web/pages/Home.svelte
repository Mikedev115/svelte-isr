<script module>
	// nothing here needs a script in the browser but the search
	export const islands = true;
</script>

<script>
	import Search from '../Search.svelte?island';
	import { Image } from 'svelte-isr';
	let { products } = $props();
</script>

<svelte:head><title>ร้านกาแฟ</title></svelte:head>

<h1>ร้านกาแฟ</h1>
<Search names={products.map(({ name }) => name)} />
<ul>
	{#each products as { id, name, price, photo } (id)}
		<li>
			{#if photo}<Image image={photo} alt={name} sizes="160px" />{/if}
			<a href="/product/{id}">{name}</a> {price} บาท
		</li>
	{/each}
</ul>
<a href="/admin">หลังร้าน</a>
