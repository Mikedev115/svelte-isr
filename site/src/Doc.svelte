<script>
	import Frame from './Frame.svelte';
	let { doc, docs, html, headings } = $props();
	let index = $derived(docs.findIndex((other) => other.slug === doc.slug));
	let previous = $derived(docs[index - 1]);
	let next = $derived(docs[index + 1]);
</script>

{#snippet list()}
	<ol>
		{#each docs as { slug, title } (slug)}
			<li><a href="{slug}.html" aria-current={slug === doc.slug ? 'page' : undefined}>{title}</a></li>
		{/each}
	</ol>
{/snippet}

<Frame {docs} current>
	<div class="doc">
		<nav class="pages" aria-label="เอกสาร">{@render list()}</nav>
		<details class="pages-small"><summary>เอกสารทั้งหมด</summary>{@render list()}</details>
		<main id="main">
			<h1>{doc.title}</h1>
			<p class="summary">{doc.summary}</p>
			<div class="prose">{@html html}</div>
			<nav class="around" aria-label="หน้าก่อนและหน้าถัดไป">
				{#if previous}<a href="{previous.slug}.html" rel="prev"><small>ก่อนหน้า</small>{previous.title}</a>{/if}
				{#if next}<a class="next" href="{next.slug}.html" rel="next"><small>ถัดไป</small>{next.title}</a>{/if}
			</nav>
			<p class="edit"><a href="https://github.com/Mikedev115/svelte-isr/edit/main/docs/{doc.file}">แก้หน้านี้บน GitHub</a></p>
		</main>
		{#if headings.length > 2}
			<nav class="toc" aria-label="ในหน้านี้">
				<b>ในหน้านี้</b>
				{#each headings as { id, text } (id)}<a href="#{id}">{text}</a>{/each}
			</nav>
		{/if}
	</div>
</Frame>
