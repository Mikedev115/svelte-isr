<script>
	import '../../../../docs.css';
	import Copy from '../../lib/Copy.svelte';
	import Search from '../../lib/Search.svelte';
	import Section from '../../lib/Section.svelte';

	let { data } = $props();
	let doc = $derived(data.doc);
</script>

<svelte:head><title>{doc.title}</title></svelte:head>
<header><strong>Docs</strong><Search titles={doc.sections.map(({ id, title }) => [id, title])} /></header>
<main>
	<h1>{doc.title}</h1>
	<div class={{ lazy: data.lazy }}>
		{#each doc.sections as section (section.id)}<Section {section} {Copy} />{/each}
	</div>
</main>
