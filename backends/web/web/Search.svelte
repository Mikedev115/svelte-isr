<script>
	let { names } = $props();
	let query = $state('');
	let found = $derived(names.filter((name) => name.includes(query)).length);
</script>

<label>ค้นหา <input bind:value={query} /></label> เจอ {found} อย่าง
