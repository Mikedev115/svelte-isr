<script>
	import { onDestroy } from 'svelte';

	// ปัดจาก bench/shop/results.json: wrk 64 การเชื่อมต่อ บน 1 คอร์
	// SvelteKit ถามหลังบ้านทุกคำขอ จึงเป็น rate × 8 วินาที
	const SECONDS = 8;
	const OUTAGE_AT = 4;
	const RUN_MS = 2600;
	const lanes = [
		{ key: 'ours', name: 'svelte-isr', kind: 'มี ISR', rate: 12000, queries: 3, p99: '~21 ms', memory: 27, survives: true },
		{ key: 'next', name: 'Next.js', kind: 'มี ISR', rate: 400, queries: 3, p99: '~640 ms', memory: 256, survives: true },
		{ key: 'kit', name: 'SvelteKit', kind: 'ไม่มี ISR', rate: 410, queries: 410 * SECONDS, p99: '~530 ms', memory: 232, survives: false }
	];
	const topRate = Math.max(...lanes.map((lane) => lane.rate));
	const mostQueries = Math.max(...lanes.map((lane) => lane.queries));
	const format = (value) => Math.round(value).toLocaleString('en-US');

	let t = $state(SECONDS);
	let running = $state(false);
	let dbDown = $state(false);
	let raf = 0;
	let started = 0;

	const downAt = $derived(dbDown ? OUTAGE_AT : null);

	function span(lane) {
		return !lane.survives && downAt !== null ? Math.min(t, downAt) : t;
	}

	function served(lane) {
		return Math.round(lane.rate * span(lane));
	}

	function errors(lane) {
		if (lane.survives || downAt === null) return 0;
		return Math.round(lane.rate * Math.max(0, t - downAt));
	}

	function queries(lane) {
		const seconds = span(lane);
		if (lane.queries === 3) return seconds <= 0.1 ? 0 : Math.min(3, Math.floor((seconds * 3) / SECONDS) + 1);
		return Math.round((lane.queries * seconds) / SECONDS);
	}

	function requestWidth(lane) {
		const value = served(lane);
		return value === 0 ? 0 : Math.max(0.5, Math.min(100, (value / (topRate * SECONDS)) * 100));
	}

	function queryWidth(lane) {
		const value = queries(lane);
		return value === 0 ? 0 : Math.max(0.5, Math.min(100, (value / mostQueries) * 100));
	}

	function run() {
		if (running) return;
		if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
			t = SECONDS;
			return;
		}
		t = 0;
		running = true;
		started = performance.now();
		raf = requestAnimationFrame(step);
	}

	function step(now) {
		// rAF's timestamp is the frame start, a hair before performance.now() in run()
		const k = Math.max(0, Math.min(1, (now - started) / RUN_MS));
		t = k * SECONDS;
		if (k < 1) raf = requestAnimationFrame(step);
		else running = false;
	}

	onDestroy(() => {
		if (typeof cancelAnimationFrame === 'function') cancelAnimationFrame(raf);
	});
</script>

<div class="loadsim">
	<div class="load-head">
		<div class="load-controls">
			<button class="main" onclick={run} disabled={running}>{running ? 'กำลังยิงโหลด…' : 'ยิงโหลด 8 วินาที'}</button>
			<label class="load-toggle">
				<input type="checkbox" bind:checked={dbDown} />
				หลังบ้านล่มกลางทาง (วินาทีที่ 4)
			</label>
		</div>
		<p class="clock"><b>{t.toFixed(1)}</b> / 8.0 วินาที</p>
	</div>
	<div class="progress" aria-hidden="true"><i style:transform="scaleX({t / SECONDS})"></i></div>
	<p class="load-hint">
		{#if dbDown}
			หลังบ้านล่มที่วินาทีที่ 4 — ดูว่าใครยังเสิร์ฟหน้าได้
		{:else if running}
			กำลังจำลอง 8 วินาที (ย่นเวลาให้ดูเร็ว ๆ)
		{:else}
			ผลด้านล่างคือ 8 วินาทีที่วัดมา — กดยิงโหลดเพื่อดูซ้ำแบบย่นเวลา แล้วลองติ๊ก “หลังบ้านล่มกลางทาง” ระหว่างนั้น
		{/if}
	</p>
	<div class="lanes">
		{#each lanes as lane (lane.key)}
			<article class={{ lane: true, ours: lane.key === 'ours' }}>
				<header class="lane-head">
					<b>{lane.name}</b>
					<span>{lane.kind}</span>
				</header>
				<div class="measure">
					<p class="figure"><b>{format(served(lane))}</b><span>คำขอที่ตอบได้</span></p>
					<div class="bar req" aria-hidden="true"><i style:width="{requestWidth(lane)}%"></i></div>
				</div>
				<div class="measure">
					<p class="figure"><b>{format(queries(lane))}</b><span>ครั้งที่ถามหลังบ้าน</span></p>
					<div class="bar db" aria-hidden="true"><i style:width="{queryWidth(lane)}%"></i></div>
				</div>
				<p class="lane-meta">ช้าสุด 1% · {lane.p99}<br />แรม {lane.memory} MB</p>
				{#if errors(lane) > 0}
					<p class="lane-note bad">หลังบ้านล่ม — เปิดหน้าไม่ได้ {format(errors(lane))} คำขอ</p>
				{:else if dbDown && t > OUTAGE_AT && lane.survives}
					<p class="lane-note ok">หลังบ้านล่ม — ยังเสิร์ฟหน้าเก่าจากแคชได้ทั้งหมด</p>
				{/if}
			</article>
		{/each}
	</div>
	<p class="load-result" aria-live="polite">
		{#if running}
			กำลังยิงโหลด…
		{:else if t >= SECONDS}
			จบ 8 วินาที — svelte-isr ตอบ {format(served(lanes[0]))} คำขอ โดยถามหลังบ้าน {format(queries(lanes[0]))} ครั้ง{dbDown ? ' และยังเปิดได้ตอนหลังบ้านล่ม' : ''}
		{:else}
			กด “ยิงโหลด 8 วินาที” เพื่อเริ่ม
		{/if}
	</p>
</div>
