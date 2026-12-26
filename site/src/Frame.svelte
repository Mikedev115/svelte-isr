<script>
	let { docs, children, current } = $props();
</script>

<a class="skip" href="#main">ข้ามไปเนื้อหา</a>
<header class="top">
	<a class="logo" href="index.html"><img src="icon.svg" alt="" width="22" height="22" /><span>svelte-isr</span></a>
	<nav aria-label="หลัก">
		<a href="{docs[0].slug}.html" aria-current={current ? 'true' : undefined}>เอกสาร</a>
		<a href="https://github.com/Mikedev115/svelte-isr">GitHub</a>
	</nav>
</header>
{@render children()}
