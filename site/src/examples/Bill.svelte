<script>
	let total = $state(840);
	let people = $state(3);
	let each = $derived(Math.ceil(total / people));
</script>

<label>
	ค่าอาหาร
	<input type="number" bind:value={total} min="0" />
</label>
<label>
	หาร {people} คน
	<input type="range" bind:value={people} min="1" max="10" />
</label>
<p>จ่ายคนละ <strong>{each} บาท</strong></p>
