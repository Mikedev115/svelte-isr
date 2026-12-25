<script>
	import { Image, Video } from 'svelte-isr';

	let { products, gallery } = $props();
</script>

<svelte:head><title>ร้านค้า</title></svelte:head>

<h1>สินค้า</h1>
<ul>
	{#each products as product (product.id)}
		<li><a href="/product/{product.id}">{product.name}</a>: {product.price} บาท</li>
	{/each}
</ul>

<h2>รูปและวิดีโอ</h2>
<form method="post" action="/upload" enctype="multipart/form-data">
	<input type="file" name="file" accept="image/*,video/*,.heic" required />
	<button>อัปโหลด</button>
</form>

<div class="gallery">
	{#each gallery as item (item.id)}
		<figure>
			{#if item.type === 'image'}
				<Image image={item} alt="" />
			{:else}
				<Video video={item}>
					{#snippet processing()}<p>กำลังแปลงวิดีโอ…</p>{/snippet}
					{#snippet failed()}<p>แปลงวิดีโอนี้ไม่ได้</p>{/snippet}
				</Video>
			{/if}
		</figure>
	{/each}
</div>

<style>
	.gallery {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
		gap: 1rem;
	}
	figure {
		margin: 0;
	}
</style>
