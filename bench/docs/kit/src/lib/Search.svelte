<script>
	let { titles } = $props();
	let dialog;
	let query = $state('');
	let found = $derived(titles.filter(([, title]) => title.toLowerCase().includes(query.toLowerCase())).slice(0, 8));
</script>

<button class="search" onclick={() => dialog.showModal()}>Search</button>
<dialog bind:this={dialog}>
	<input bind:value={query} placeholder="Search" />
	{#each found as [id, title] (id)}<p><a href="#{id}" onclick={() => dialog.close()}>{title}</a></p>{/each}
</dialog>
