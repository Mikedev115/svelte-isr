<script>
	/**
	 * video: what `media.save` or `media.get` returned
	 * processing, failed: snippets to show below the poster until it can play
	 */
	let { video, processing, failed, children, ...rest } = $props();
</script>

{#if video.status === 'ready'}
	<!-- nothing but the poster is loaded until someone presses play -->
	<!-- svelte-ignore a11y_media_has_caption -->
	<video
		controls
		playsinline
		preload="none"
		{...rest}
		class={['svelte-box-video', rest.class]}
		poster={video.poster}
		width={video.width}
		height={video.height}
	>
		{#each video.sources as source (source.src)}
			<source src={source.src} type={source.type} />
		{/each}
		{@render children?.()}
	</video>
{:else}
	<img
		class={['svelte-box-video', rest.class]}
		src={video.poster}
		width={video.width}
		height={video.height}
		alt=""
	/>
	{@render (video.status === 'failed' ? failed : processing)?.()}
{/if}

<style>
	:global(:where(.svelte-box-video)) {
		max-width: 100%;
		height: auto;
	}
</style>
