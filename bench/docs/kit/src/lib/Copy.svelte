<script>
	let { text } = $props();
	let done = $state(false);
</script>

<button onclick={() => navigator.clipboard.writeText(text).then(() => (done = true))}>{done ? 'Copied' : 'Copy'}</button>
