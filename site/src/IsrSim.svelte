<script>
	// The rules of src/isr/cache.rs with a clock that the visitor moves.
	const FRESH = 60;
	let now = $state(0);
	let price = $state(65);
	let dbUp = $state(true);
	let page = $state(null);
	let queries = $state({ without: 0, isr: 0 });
	let log = $state([]);
	let failedAt = null;
	let next = 0;

	function add(entry) {
		log = [{ id: next++, now, ...entry }, ...log].slice(0, 20);
	}

	function visit() {
		const without = dbUp ? { wait: '100 ms', text: `${price} บาท` } : { wait: '–', text: 'หน้าเว็บพัง' };
		queries.without++;

		const fresh = page && !page.stale && now - page.at < FRESH;
		let isr;
		if (page) {
			isr = {
				wait: '0.4 ms',
				text: `${page.price} บาท`,
				status: fresh ? 'HIT' : 'STALE',
				note: fresh ? 'หน้าที่เก็บไว้' : dbUp ? 'หน้าเก่า กำลังทำหน้าใหม่เบื้องหลัง' : 'หน้าเก่า ดีกว่าหน้าพัง'
			};
		} else {
			isr = { wait: '100 ms', text: `${price} บาท`, status: 'MISS', note: 'คนแรกรอเรนเดอร์' };
		}
		// after a failure it waits 5 seconds before it asks again
		if (!fresh && !(page && failedAt === now)) {
			queries.isr++;
			if (dbUp) page = { price, at: now, stale: false };
			else failedAt = now;
		}
		add({ without, isr });
	}

	function changePrice() {
		price = price === 65 ? 59 : 65;
		if (page) page.stale = true;
		add({ event: `เจ้าของร้านแก้ราคาเป็น ${price} บาท แล้วตอบ X-Isr-Refresh: products` });
	}

	function wait() {
		now += FRESH;
		add({ event: 'เวลาผ่านไป 1 นาที หน้าเริ่มเก่า' });
	}

	function toggle() {
		dbUp = !dbUp;
		failedAt = null;
		add({ event: dbUp ? 'หลังบ้านกลับมาแล้ว' : 'หลังบ้านล่ม' });
	}

	// something to look at before the first click
	visit();
	visit();
	changePrice();
	visit();
	visit();
</script>

<div class="controls">
	<button class="main" onclick={visit}>เปิดหน้าเว็บ</button>
	<button onclick={changePrice} disabled={!dbUp}>แก้ราคา</button>
	<button onclick={wait}>รอ 1 นาที</button>
	<button onclick={toggle} aria-pressed={!dbUp}>{dbUp ? 'ปิดหลังบ้าน' : 'เปิดหลังบ้าน'}</button>
</div>

<table>
	<thead>
		<tr><th scope="col">ไม่มี ISR</th><th scope="col">มี svelte-isr</th></tr>
	</thead>
	<tbody aria-live="polite">
		{#each log as entry (entry.id)}
			{#if entry.event}
				<tr class="event"><td colspan="2">{entry.event}</td></tr>
			{:else}
				<tr>
					<td class={{ broken: entry.without.wait === '–' }}>
						<b>{entry.without.text}</b> <span>{entry.without.wait}</span>
					</td>
					<td>
						<b>{entry.isr.text}</b> <span>{entry.isr.wait}</span>
						<small><code>{entry.isr.status}</code> {entry.isr.note}</small>
					</td>
				</tr>
			{/if}
		{/each}
	</tbody>
	<tfoot>
		<tr>
			<td>ถามหลังบ้าน {queries.without} ครั้ง</td>
			<td>ถามหลังบ้าน {queries.isr} ครั้ง</td>
		</tr>
	</tfoot>
</table>
