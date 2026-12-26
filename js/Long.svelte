<!--
@component
Long content, such as an article: the browser lays out each part only when it
comes near the screen. The text is all there, for searching and for links to it.

`height` is a guess for one part, until the browser has seen it.
-->
<script>
	let { height = '5rem', children, ...rest } = $props();
</script>

<div {...rest} style:--svelte-isr-height={height}>{@render children?.()}</div>

<style>
	div > :global(*) {
		content-visibility: auto;
		contain-intrinsic-size: auto var(--svelte-isr-height);
	}
</style>
