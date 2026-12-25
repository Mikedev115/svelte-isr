<script>
	let { user, products } = $props();
</script>

<svelte:head><title>หลังร้าน</title></svelte:head>

<h1>สวัสดี {user}</h1>
{#each products as { id, name, price } (id)}
	<form method="post" action="/admin/price">
		<input type="hidden" name="id" value={id} />
		<label>{name} <input type="number" name="price" value={price} min="0" required /></label>
		<button>บันทึก</button>
	</form>
	<form method="post" action="/admin/photo" enctype="multipart/form-data">
		<input type="hidden" name="id" value={id} />
		<label>รูป{name} <input type="file" name="photo" accept="image/*,.heic" required /></label>
		<button>อัปโหลด</button>
	</form>
{/each}
