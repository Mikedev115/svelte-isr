<script>
	import { Image } from 'svelte-isr';
	import '../../../shop.css';

	let { products } = $props();
	let cart = $state(0);
</script>

<svelte:head><title>ร้านกาแฟ</title></svelte:head>

<header><h1>ร้านกาแฟ</h1><span>ตะกร้า {cart}</span></header>
<main>
	{#each products as product, i (product.id)}
		<article>
			<Image image={product.photo} alt={product.name} sizes="(min-width: 900px) 25vw, 50vw" priority={i < 2} />
			<h2>{product.name}</h2>
			<p>{product.price} บาท</p>
			<button onclick={() => cart++}>ใส่ตะกร้า</button>
		</article>
	{/each}
</main>
