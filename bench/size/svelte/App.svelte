<script>
	let tasks = $state(['ชงกาแฟ']);
	let name = $state('');

	function add(event) {
		event.preventDefault();
		tasks.push(name);
		name = '';
	}
</script>

<form onsubmit={add}>
	<input bind:value={name} aria-label="งานใหม่" required />
	<button>เพิ่ม</button>
</form>
<ul>
	{#each tasks as task}
		<li>{task}</li>
	{/each}
</ul>
