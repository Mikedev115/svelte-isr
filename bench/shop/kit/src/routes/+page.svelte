<script>
	import '../../../shop.css';

	let { data } = $props();
	let cart = $state(0);
	const photos = import.meta.glob('../lib/photos/*.jpg', {
		eager: true,
		import: 'default',
		query: { enhanced: true, w: '1280;960;640;320' }
	});
</script>

<svelte:head><title>ร้านกาแฟ</title></svelte:head>

<header><h1>ร้านกาแฟ</h1><span>ตะกร้า {cart}</span></header>
<main>
	{#each data.products as product, i (product.id)}
		<article>
			<enhanced:img
				src={photos[`../lib/photos/${product.id}.jpg`]}
				alt={product.name}
				sizes="(min-width: 900px) 25vw, 50vw"
				loading={i < 2 ? 'eager' : 'lazy'}
				fetchpriority={i < 2 ? 'high' : undefined}
			/>
			<h2>{product.name}</h2>
			<p>{product.price} บาท</p>
			<button onclick={() => cart++}>ใส่ตะกร้า</button>
		</article>
	{/each}
</main>
