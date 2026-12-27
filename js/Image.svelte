<script>
	/**
	 * image: what `media.save` or `media.get` returned
	 * alt: describes the image, or '' if it is decoration
	 * sizes: how wide it is shown, e.g. '(min-width: 800px) 50vw, 100vw'
	 * priority: for the main image at the top of a page
	 */
	let { image, alt, sizes, priority = false, ...rest } = $props();
	// "auto" uses the real width in the layout. It only works for lazy images.
	const shown = $derived(sizes ?? (priority ? '100vw' : 'auto, 100vw'));
</script>

{#snippet img()}
	<img
		{...rest}
		class={['svelte-isr-image', rest.class]}
		loading={priority ? 'eager' : 'lazy'}
		fetchpriority={priority ? 'high' : undefined}
		decoding="async"
		sizes={shown}
		srcset={image.srcset}
		src={image.src}
		width={image.width}
		height={image.height}
		{alt}
		style:background-image={image.placeholder && `url("${image.placeholder}")`}
	/>
{/snippet}

{#if image.avif}
	<!-- no box of its own, so the image takes part in the layout as before -->
	<picture style:display="contents">
		<source type="image/avif" srcset={image.avif} sizes={shown} />
		{@render img()}
	</picture>
{:else}
	{@render img()}
{/if}

<style>
	/* :where() has no weight, so any style of the page wins */
	:global(:where(.svelte-isr-image)) {
		max-width: 100%;
		height: auto;
		background-size: cover;
	}
</style>
