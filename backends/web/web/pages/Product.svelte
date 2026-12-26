<script>
	let { product } = $props();
	let count = $state(1);
</script>

<svelte:head><title>{product.name}</title></svelte:head>

<h1>{product.name}</h1>
<p>{product.price} บาท</p>
<p>{count} แก้ว รวม {(product.price * count).toLocaleString('th-TH', { style: 'currency', currency: 'THB' })}</p>
<button onclick={() => count++}>เพิ่ม</button>
<a href="/">กลับ</a>
