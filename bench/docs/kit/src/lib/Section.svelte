<script>
	let { section, Copy } = $props();
</script>

<section id={section.id}>
	<h2>{section.title}</h2>
	{#each section.paragraphs as text}<p>{text}</p>{/each}
	<ul>{#each section.items as item}<li>{item}</li>{/each}</ul>
	<pre><code>{section.code}</code></pre>
	<Copy text={section.code} />
	<table><tbody>{#each section.rows as row}<tr>{#each row as cell}<td>{cell}</td>{/each}</tr>{/each}</tbody></table>
</section>
