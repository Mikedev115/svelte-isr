<script module>
	export const islands = true;
</script>

<script>
	import '../../../docs.css';
	import { Long } from 'svelte-isr';
	import Copy from '../parts/Copy.svelte?island=visible';
	import Search from '../parts/Search.svelte?island';
	import Section from '../parts/Section.svelte';

	let { doc } = $props();
</script>

<svelte:head><title>{doc.title}</title></svelte:head>
<header><strong>Docs</strong><Search titles={doc.sections.map(({ id, title }) => [id, title])} /></header>
<main>
	<h1>{doc.title}</h1>
	<Long height="700px">
		{#each doc.sections as section (section.id)}<Section {section} {Copy} />{/each}
	</Long>
</main>
