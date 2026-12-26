<script module>
	export const islands = true;
</script>

<script>
	import { Long } from 'svelte-isr';
	import Search from '../Search.svelte?island';
	import Comments from '../Comments.svelte?island=visible';
	import Chapter from '../Chapter.svelte';

	let { chapters, comments } = $props();
</script>

<Search placeholder="ค้นหา" />
<Long height="40rem">
	{#each chapters as chapter}<Chapter {chapter} />{/each}
</Long>
<Comments {comments} />
