<script>
	let { product } = $props();
	let count = $state(1);
</script>

<svelte:head><title>{product.name}</title></svelte:head>

<h1>{product.name}</h1>
<p>{count} แก้ว รวม {product.price * count} บาท</p>
<button onclick={() => count++}>เพิ่ม</button>
<a href="/">กลับ</a>
