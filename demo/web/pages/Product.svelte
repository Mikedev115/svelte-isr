<script>
	let { product } = $props();
	let count = $state(1);
	let total = $derived(count * product.price);
</script>

<svelte:head><title>{product.name}</title></svelte:head>

<h1>{product.name}</h1>
<p>ราคา {product.price} บาท</p>
<button onclick={() => count++}>จำนวน {count}</button>
<p id="total">รวม {total} บาท</p>
<a href="/">กลับ</a>

<style>
	h1 {
		color: orangered;
	}
</style>
