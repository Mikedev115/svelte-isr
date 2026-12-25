<script>
	import { Image } from 'svelte-isr';
	let { products } = $props();
</script>

<svelte:head><title>ร้านกาแฟ</title></svelte:head>

<h1>ร้านกาแฟ</h1>
<ul>
	{#each products as { id, name, price, photo } (id)}
		<li>
			{#if photo}<Image image={photo} alt={name} sizes="160px" />{/if}
			<a href="/product/{id}">{name}</a> {price} บาท
		</li>
	{/each}
</ul>
<a href="/admin">หลังร้าน</a>
