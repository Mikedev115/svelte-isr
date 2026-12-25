<script>
	import { flip } from 'svelte/animate';
	import { fade } from 'svelte/transition';

	const menu = [
		{ id: 1, name: 'ลาเต้', price: 65 },
		{ id: 2, name: 'ชาไทย', price: 45 },
		{ id: 3, name: 'อเมริกาโน่', price: 55 },
		{ id: 4, name: 'ชาเขียว', price: 50 },
		{ id: 5, name: 'โกโก้', price: 60 }
	];
	let query = $state('');
	let cheap = $state(false);
	let shown = $derived(
		menu
			.filter((item) => item.name.includes(query))
			.sort((a, b) => cheap ? a.price - b.price : 0)
	);
</script>

<label>
	ค้นหา
	<input type="search" bind:value={query} />
</label>
<label>
	<input type="checkbox" bind:checked={cheap} />
	ถูกสุดขึ้นก่อน
</label>

<ul>
	{#each shown as item (item.id)}
		<li animate:flip={{ duration: 300 }} transition:fade>
			{item.name} <span>{item.price} บาท</span>
		</li>
	{/each}
</ul>
