---
title: Svelte ใน 10 นาที
summary: ทุกอย่างที่ต้องรู้เพื่อเขียนหน้าแรก
---

Svelte คือ HTML ที่เติมสมองได้ ถ้าเขียน HTML เป็น คุณอ่านโค้ดหน้านี้ออกเกินครึ่งแล้ว

## คอมโพเนนต์คือไฟล์หนึ่งไฟล์

ไฟล์ `.svelte` มีได้สามส่วน: โค้ด หน้าตา และสไตล์ ไม่ต้องมีครบก็ได้

```svelte title="Hello.svelte"
<script>
	let name = 'มะลิ';
</script>

<h1>สวัสดี {name}</h1>

<style>
	h1 { color: orangered; }
</style>
```

สไตล์มีผลเฉพาะไฟล์นี้ `h1` ในหน้าอื่นไม่เปลี่ยนสีตาม จึงตั้งชื่อ class สั้นๆ ได้โดยไม่ชนกัน

## ค่าที่เปลี่ยนแล้วหน้าจอเปลี่ยนตาม

ใส่ `$state` ให้ค่าที่จะเปลี่ยน แล้วแก้ค่าเหมือนตัวแปรธรรมดา

```svelte title="Counter.svelte"
<script>
	let count = $state(0);
	let double = $derived(count * 2);
</script>

<button onclick={() => count++}>
	{count} × 2 = {double}
</button>
```

- `$state(0)` คือค่าที่หน้าจอเฝ้าดู
- `$derived(...)` คือค่าที่คำนวณจากค่าอื่น Svelte คำนวณใหม่ให้เอง

ใช้กับ array และ object ได้ด้วย `todos.push(...)` แล้วหน้าจอเปลี่ยนเลย ไม่ต้องสร้างชุดใหม่

## รับค่าจากข้างนอก

```svelte title="Price.svelte"
<script>
	let { name, price = 0 } = $props();
</script>

<p>{name}: {price.toLocaleString('th-TH')} บาท</p>
```

หน้าเว็บทุกหน้าใน `web/pages/` รับข้อมูลจาก Rust ทางนี้

## เงื่อนไขและรายการ

```svelte title="List.svelte"
<script>
	let { products } = $props();
</script>

{#if products.length === 0}
	<p>ยังไม่มีสินค้า</p>
{:else}
	<ul>
		{#each products as product (product.id)}
			<li>{product.name}</li>
		{/each}
	</ul>
{/if}
```

`(product.id)` บอก Svelte ว่าแถวไหนคือของชิ้นไหน ใส่ไว้เสมอเมื่อรายการเพิ่ม ลบ หรือสลับที่ได้

## ช่องกรอก

`bind:value` ผูกช่องกรอกกับตัวแปรทั้งสองทาง

```svelte title="Search.svelte"
<script>
	let { products } = $props();
	let query = $state('');
	let found = $derived(products.filter((product) => product.name.includes(query)));
</script>

<input bind:value={query} placeholder="ค้นหา" />
<p>เจอ {found.length} รายการ</p>
```

## แอนิเมชันมาในตัว

```svelte title="Toast.svelte"
<script>
	import { fly } from 'svelte/transition';
	let open = $state(false);
</script>

<button onclick={() => (open = !open)}>เปิด/ปิด</button>
{#if open}
	<p transition:fly={{ y: 20 }}>เรียบร้อย</p>
{/if}
```

## ทำงานกับสิ่งนอกหน้าจอ

`$effect` ทำงานหลังหน้าจออัปเดต และเก็บกวาดให้ตอนคอมโพเนนต์หายไป ใช้กับนาฬิกา แผนที่ หรือ `localStorage`

```svelte title="Clock.svelte"
<script>
	let now = $state(new Date());

	$effect(() => {
		const timer = setInterval(() => (now = new Date()), 1000);
		return () => clearInterval(timer);
	});
</script>

<time>{now.toLocaleTimeString('th-TH')}</time>
```

อย่าใช้ `$effect` เพื่อคำนวณค่า ใช้ `$derived` แทน

## ถ้าเคยเขียนอย่างอื่นมา

| คุ้นกับ | ใน Svelte |
|---|---|
| React `useState` | `let x = $state(0)` แล้วแก้ `x` ตรงๆ |
| React `useMemo` | `$derived(...)` ไม่ต้องบอกว่าขึ้นกับอะไร |
| React `useEffect` | `$effect(...)` ไม่ต้องบอกว่าขึ้นกับอะไร |
| Vue `ref`, `computed` | `$state`, `$derived` ไม่ต้องมี `.value` |
| Python f-string `{name}` | `{name}` เหมือนกัน |
| Jinja `{% for %}` | `{#each ... as ...}` |

อยากรู้ลึกกว่านี้ [บทเรียนทางการของ Svelte](https://svelte.dev/tutorial) มีให้ลองเขียนในเบราว์เซอร์
