<script>
	import { Image } from 'svelte-isr';
	import Frame from './Frame.svelte';
	import coffee from './coffee.json';

	let { docs, code, lines, size, shop, long, script } = $props();

	const ours = shop['svelte-isr'];
	const next = shop['Next.js'];
	const kit = shop['SvelteKit'];

	const number = (value) => Math.round(value).toLocaleString('en-US');
	// ค่าที่แกว่งตามงานอื่นบนเครื่อง จึงบอกแค่สองหลัก
	const rough = (value) => `~${number(Number(value.toPrecision(2)))}`;
	const kb = (bytes) => (bytes / 1000).toFixed(1);
	const names = { svelte: 'Svelte', vue: 'Vue', react: 'React' };
	const bytes = Object.fromEntries(size.map((row) => [row.name, row.bytes]));
	const largest = Math.max(...size.map((row) => row.bytes));

	const spec = [
		{ term: 'ออกแบบสำหรับ', text: 'Svelte 5' },
		{ term: 'JavaScript', text: `${ours.scriptKB} KB (gzip ทั้งหน้า)`, count: true },
		{ term: 'หนึ่งคอร์', text: `${rough(ours.requestsPerSecondOneCore)} ครั้ง/วินาที`, count: true },
		{ term: 'คนช้าสุด 1%', text: `${rough(ours.p99ms)} ms`, count: true },
		{ term: 'แรมหลังรับโหลด', text: `${ours.memoryMB} MB`, count: true },
		{ term: 'ใบอนุญาต', text: 'MIT' }
	];

	const cell = (key, value, unit) => {
		if (key === 'okInOutage') return `${Math.round(value * 100)}%`;
		if (key.endsWith('KB')) return `${value.toFixed(1)} KB`;
		if (key === 'p99ms' || key.startsWith('requestsPerSecond')) return `${rough(value)} ${unit}`;
		return `${number(value)} ${unit}`;
	};

	const rows = [
		['ภาพใหญ่สุดขึ้นจอ (LCP)', 'lcpMs', 'ms', 'low'],
		['ปุ่มกดได้', 'interactiveMs', 'ms', 'low'],
		['JavaScript', 'scriptKB', 'KB', 'low'],
		['รูป', 'imageKB', 'KB', 'low'],
		['รวมทั้งหน้า', 'totalKB', 'KB', 'low'],
		['ครั้ง/วินาที · 1 คอร์', 'requestsPerSecondOneCore', 'ครั้ง', 'high'],
		['ครั้ง/วินาที · 4 คอร์', 'requestsPerSecond', 'ครั้ง', 'high'],
		['คนช้าสุด 1% (p99)', 'p99ms', 'ms', 'low'],
		['แรมหลังรับโหลด', 'memoryMB', 'MB', 'low'],
		['ถามหลังบ้าน · ยิงโหลด 13 วินาที', 'queries', 'ครั้ง', 'low'],
		['ถามหลังบ้าน · 100 คนพร้อมกัน', 'crowdQueries', 'ครั้ง', 'low'],
		['เปิดได้ตอนหลังบ้านล่ม', 'okInOutage', '', 'high']
	].map(([label, key, unit, better]) => {
		const values = [ours[key], next[key], kit[key]];
		const best = better === 'low' ? Math.min(...values) : Math.max(...values);
		return {
			label,
			cells: values.map((value) => ({ best: value === best, text: cell(key, value, unit), count: true }))
		};
	});

	const lazy = ', lazy layout';
	const reading = [
		['ข้อความขึ้นจอ (LCP)', 'lcpMs', 'ms'],
		['ปุ่มกดได้', 'readyMs', 'ms'],
		['หน้าจอค้าง', 'blockedMs', 'ms'],
		['JavaScript', 'scriptKB', 'KB'],
		['รวมทั้งหน้า', 'totalKB', 'KB'],
		['แรมของ JavaScript', 'heapMB', 'MB']
	].map(([label, key, unit]) => {
		const sites = ['svelte-isr', 'Next.js', 'SvelteKit', 'Next.js' + lazy, 'SvelteKit' + lazy];
		const values = sites.map((site) => long[site][key]);
		const text = (value) => `${unit === 'MB' ? value.toFixed(1) : number(value)} ${unit}`;
		return { label, cells: values.map((value) => ({ best: value === Math.min(...values), text: text(value), count: true })) };
	});
	const seconds = (ms) => (ms / 1000).toFixed(1);

	const ratio = (bytes.react / bytes.svelte).toFixed(1);
</script>

{#snippet source(name, title)}
	<figure class="code">
		<figcaption><b>{title}</b><span>{lines[name]} บรรทัด</span></figcaption>
		{@html code[name]}
	</figure>
{/snippet}

<Frame {docs}>
	<main id="main" class="landing">
		<section class="hero">
			<div class="hero-text">
				<p class="stamp">svelte-isr 0.3.1 · ไลบรารีสำหรับ Svelte · MIT</p>
				<h1>หน้า Svelte <br />ที่โหลด<em>ไวขึ้น</em></h1>
				<p class="lede">
					svelte-isr คือไลบรารีสำหรับ Svelte โดยตรง — เรนเดอร์หน้าเป็น HTML ตั้งแต่เซิร์ฟเวอร์
					เก็บหน้าไว้แจกแบบ ISR แปลงรูปกับวิดีโอให้ ส่ง JavaScript แค่ {ours.scriptKB} KB ต่อหน้า
					เบราว์เซอร์จึงได้หน้าไวขึ้น ไม่ต้องใช้ SvelteKit และไม่ต้องมี Node ตอนรัน
				</p>
				<p class="actions">
					<a class="button" href="start.html">เริ่มใช้งาน</a>
					<a class="button quiet" href="#measured">ดูตัวเลขที่วัด</a>
				</p>
				<div class="meter" data-meter hidden>
					<p class="meter-line"><b data-count="">0 ms</b> <span>หน้านี้ขึ้นจอบนอุปกรณ์นี้ · วัดสดจากเบราว์เซอร์</span></p>
					<div class="meter-ruler" aria-hidden="true"><i data-meter-fill></i></div>
					<p class="meter-scale" aria-hidden="true"><span>0</span><span>1 วินาที</span></p>
				</div>
			</div>
			<aside class="spec" aria-label="สเปกย่อ">
				<p class="spec-head"><span>สเปกย่อ</span><span>bench/shop</span></p>
				<dl>
					{#each spec as { term, text, count } (term)}
						<div><dt>{term}</dt><dd data-count={count ? '' : undefined}>{text}</dd></div>
					{/each}
				</dl>
				<p class="spec-foot"><a href="#measured">ดูที่มาของตัวเลขทั้งหมด</a></p>
			</aside>
		</section>

		<section class="wide" id="inside">
			<header class="shead">
				<p class="tag">Web · Dev · Isr · Media</p>
				<h2>ได้อะไรบ้าง</h2>
				<p class="lead">ทุกอย่างที่ทำให้หน้า Svelte โหลดไวและยังสด — อยู่ในเซิร์ฟเวอร์ตัวเดียว</p>
			</header>

			<article class="part">
				<div class="part-text">
					<p class="module">web</p>
					<h3>เรนเดอร์ Svelte เป็นหน้าเว็บ</h3>
					<p>วางไฟล์ใน <code>web/pages/</code> — ชื่อไฟล์คือชื่อหน้า — แยก CSS กับ JavaScript ตามหน้า ฝัง CSS ที่เล็กให้ในหน้า และบีบอัดทุกอย่างตั้งแต่ตอน build</p>
					<p>เงินกับวันที่ออกมาถูกตามภาษาด้วย <code>toLocaleString</code> หน้าไหนวนไม่รู้จบก็ถูกหยุดเอง หน้าอื่นไม่ล่มตาม</p>
				</div>
				{@render source('Config', 'vite.config.js')}
			</article>

			<article class="part">
				<div class="part-text">
					<p class="module">dev</p>
					<h3>บันทึกไฟล์แล้วหน้าเปลี่ยนทันที</h3>
					<p>ระหว่างเขียนเปิด <code>svelte-isr dev</code> ไว้ — แก้ <code>Home.svelte</code> แล้วกดบันทึก หน้าเว็บก็เปลี่ยนตาม ไม่ต้อง build ไม่ต้องรีสตาร์ต (โหมด dev ไม่เก็บหน้าไว้)</p>
				</div>
				{@render source('Dev', 'terminal')}
			</article>

			<article class="part">
				<div class="part-text">
					<p class="module">isr</p>
					<h3>เก็บหน้าไว้แจก แล้วทำใหม่เงียบ ๆ</h3>
					<p>บอกหน้าที่ทุกคนเห็นเหมือนกันไว้ใน <code>cache</code> — คนแรกเรนเดอร์ครั้งเดียว คนถัดไปได้ HTML ที่เก็บไว้เลย ครบเวลาก็ทำหน้าใหม่เบื้องหลัง หรือสั่งอัปเดตด้วย header <code>X-Isr-Expire</code> / <code>X-Isr-Refresh</code> หน้าใน cache จะไม่ส่ง cookie หรือ header ของผู้ใช้ต่อ</p>
				</div>
				<ul class="facts">
					<li><b>0.4 ms</b><span>ดึงหน้าที่เก็บไว้ เทียบกับ 100 ms ถ้าต้องเรนเดอร์ใหม่</span></li>
					<li><b>1 ครั้ง</b><span>หลังบ้านถูกถามครั้งเดียว แม้คนเข้าพร้อมกันร้อยคน</span></li>
					<li><b>60 วิ</b><span>อายุหน้าเริ่มต้น ตั้งได้ด้วย X-Isr-Revalidate</span></li>
					<li><b>100%</b><span>หน้าเว็บยังเปิดได้ตอนหลังบ้านล่ม — ใส่ <code>cacheDir</code> แล้วเปิดเซิร์ฟเวอร์ใหม่ระหว่างนั้นก็ยังได้</span></li>
				</ul>
			</article>

			<article class="part">
				<div class="part-text">
					<p class="module">media</p>
					<h3>โยนรูปกับวิดีโอเข้ามา</h3>
					<p>HEIC จาก iPhone, PNG ก้อนใหญ่ หรือ TIFF กลายเป็น WebP หลายขนาดตามที่หน้าเว็บขอ รูปถ่ายได้ AVIF ที่เล็กกว่าอีกราว 40% วิดีโอกลายเป็น MP4 ที่เปิดได้ทุกเครื่อง แปลงบนเซิร์ฟเวอร์ของคุณเองด้วย ffmpeg</p>
					<dl class="weights">
						<div><dt>ต้นฉบับ PNG</dt><dd>467 KB</dd></div>
						<div><dt>600 px</dt><dd>31 KB</dd></div>
						<div><dt>320 px</dt><dd>11 KB</dd></div>
					</dl>
					<a href="media.html">วิธีใช้รูปและวิดีโอ</a>
				</div>
				<figure class="photo">
					<Image image={coffee} alt="ถ้วยกาแฟบนโต๊ะ มองจากด้านบน" sizes="(min-width: 900px) 540px, 100vw" />
					<figcaption>รูปนี้ผ่าน svelte-isr มาแล้ว — ถ่ายโดย Rachel Michetti (CC0)</figcaption>
				</figure>
			</article>

			<article class="part">
				<div class="part-text">
					<p class="module">media · ใหม่ใน 0.3</p>
					<h3>อัปโหลดพร้อมกันก็มีคิวให้ ไม่อยากใช้ก็ปิดได้</h3>
					<p>งานแปลงเข้าคิวและทำพร้อมกันได้ไม่กี่งาน บน Linux ffmpeg ยอมให้หน้าเว็บใช้ซีพียูก่อน ใครรอเกิน 30 วินาทีได้คำตอบ 503 ให้ส่งใหม่ แทนที่เซิร์ฟเวอร์จะแรมหมด</p>
					<p>ทั้งหมดนี้ปิดอยู่จนกว่าจะใส่ <code>media</code> และเลือกปิดเฉพาะส่วนได้ เช่น <code>mediaOff: ['video']</code> เพื่อรับแต่รูป</p>
					<a href="media.html">ดูคิวและวิธีเลือกปิด</a>
				</div>
				<ul class="facts">
					<li><b>17 / 20</b><span>คลิป 4K HDR ที่ส่งพร้อมกันแล้วผ่าน ที่เหลือได้คำตอบให้ส่งใหม่ รุ่นก่อนผ่าน 0 และ 4</span></li>
					<li><b>0 ครั้ง</b><span>ffmpeg ถูกปิดเพราะแรมหมด รุ่นก่อน 7 และ 16 ครั้ง</span></li>
					<li><b>0.9 GB</b><span>แรมตอนแปลงคลิป 4K HDR เป็น AV1 รุ่นก่อน 1.9 GB</span></li>
					<li><b>2 GB</b><span>แรมของเครื่องที่วัดคิว 4 คอร์ ลองอย่างละ 2 รอบ ด้วยคลิปที่สร้างจาก ffmpeg</span></li>
				</ul>
			</article>
		</section>

		<section class="wide" id="svelte">
			<header class="shead">
				<p class="tag">Svelte · React</p>
				<h2>งานเดียวกัน ส่งน้อยกว่าหลายเท่า</h2>
				<p class="lead">รายการสิ่งที่ต้องทำแบบเดียวกัน เขียนสองแบบ — Svelte แก้ตัวแปรตรง ๆ หน้าจอเปลี่ยนตามเอง ไม่ต้องมีฟังก์ชันคู่สำหรับแก้ค่า และไม่ต้องสร้าง array ใหม่ส่งกลับไป</p>
			</header>
			<div class="versus">
				<div>
					{@render source('Tasks', 'Tasks.svelte')}
					<div class="live">
						<p class="hint">โค้ดข้างบนกำลังทำงานอยู่ตรงนี้</p>
						<div data-island="Tasks"></div>
					</div>
				</div>
				{@render source('React', 'App.jsx')}
			</div>
			<div class="bars">
				<h3>JavaScript ที่เบราว์เซอร์โหลด (gzip) <span>— React ส่งมากกว่า {ratio} เท่า</span></h3>
				<dl>
					{#each size as { name, bytes, version } (name)}
						<dt>{names[name]} <span>{version}</span></dt>
						<dd class={{ ours: name === 'svelte' }}>
							<i style:width="{(bytes / largest) * 100}%"></i><b>{kb(bytes)} KB</b>
						</dd>
					{/each}
				</dl>
				<p class="note">แอปใหญ่ขึ้นช่องว่างจะแคบลง เพราะโค้ดของคุณเองก็โตขึ้นด้วย</p>
			</div>
		</section>

		<section class="wide" id="long">
			<header class="shead">
				<p class="tag">Islands · Long</p>
				<h2>หน้าอ่านยาว ๆ ก็ยังลื่น</h2>
				<p class="lead">เอกสารหรือบทความมีที่ให้กดไม่กี่จุด — บอกว่าจุดไหนกดได้ด้วย <code>?island</code> เบราว์เซอร์โหลดโค้ดแค่ตรงนั้น ที่เหลือเป็น HTML ล้วน ส่วน <code>&lt;Long&gt;</code> จัดหน้าเฉพาะที่อยู่ใกล้จอ</p>
			</header>
			<article class="part">
				<div class="part-text">
					<h3>เอกสาร 900 หัวข้อในหน้าเดียว</h3>
					<p>บนมือถือเน็ตช้า ปุ่มกดได้ใน {seconds(long['svelte-isr'].readyMs)} วินาที — Next.js ใช้ {seconds(long['Next.js'].readyMs)} และ SvelteKit ใช้ {seconds(long.SvelteKit.readyMs)} วินาที</p>
					<p>ข้อความอยู่ในหน้าครบ ค้นในหน้าและลิงก์ไปหัวข้อใช้ได้ตามปกติ อ่านได้แม้ปิด JavaScript</p>
					<a href="pages.html">วิธีใช้ islands</a>
				</div>
				{@render source('Article', 'web/pages/Article.svelte')}
			</article>
			<div class="scroll results-wrap" tabindex="0" role="region" aria-label="ผลวัดหน้าเอกสาร">
				<table class="results">
					<thead>
						<tr>
							<td></td>
							<th scope="col">svelte-isr</th>
							<th scope="col">Next.js</th>
							<th scope="col">SvelteKit</th>
							<th scope="col">Next.js + lazy</th>
							<th scope="col">SvelteKit + lazy</th>
						</tr>
					</thead>
					<tbody>
						{#each reading as { label, cells } (label)}
							<tr>
								<th scope="row">{label}</th>
								{#each cells as { text, best, count }, index (index)}<td class={{ best }} data-count={count ? '' : undefined}>{text}</td>{/each}
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
			<p class="note">วัดด้วยรุ่น 0.2 ค่ากลาง 7 รอบ บนเครื่องที่มีงานอื่นรันอยู่ ให้ดูที่ส่วนต่าง · lazy คือเติม <code>content-visibility</code> ให้เอง ซึ่งทำได้ในทุกเฟรมเวิร์ก · <a href="https://github.com/Mikedev115/svelte-isr/tree/main/bench">วิธีวัดและโค้ดให้รันเอง</a></p>
		</section>

		<section class="wide" id="isr">
			<header class="shead">
				<p class="tag">Isr</p>
				<h2>เร็วเหมือนไฟล์นิ่ง แต่ข้อมูลยังสด</h2>
				<p class="lead">ISR เก็บ HTML ที่เรนเดอร์แล้วไว้แจก คนถัดไปไม่ต้องรอใคร ครบเวลาแล้วเซิร์ฟเวอร์ค่อยทำหน้าใหม่เบื้องหลัง หลังบ้านสั่งอัปเดตได้ด้วย <code>X-Isr-Expire</code> หรือ <code>X-Isr-Refresh</code> — ลองกดเล่น: เปิดหน้าเว็บ · แก้ราคา · รอ 1 นาที · ปิดหลังบ้าน</p>
			</header>
			<div class="sim" data-island="IsrSim"></div>
			<p class="note">แบบจำลองในเบราว์เซอร์ ใช้กฎเดียวกับโค้ดจริง: 100 ms คือเวลาที่ต้องถามหลังบ้านแล้วเรนเดอร์ 0.4 ms คือเวลาที่ดึงหน้าที่เก็บไว้ · <a href="isr.html">วิธีตั้งค่า ISR</a></p>
		</section>

		<section class="wide" id="load">
			<header class="shead">
				<p class="tag">Load</p>
				<h2>ตอนคนแห่เข้า</h2>
				<p class="lead">สมมติว่ามีคน 64 คนเปิดหน้าเดิมรัว ๆ พร้อมกัน 8 วินาที บนเซิร์ฟเวอร์ 1 คอร์ — กดยิงโหลดดูว่าถามหลังบ้านกี่ครั้ง ใครตอบทัน และลองปิดหลังบ้านกลางทางว่าใครรอด</p>
			</header>
			<div class="sim" data-island="LoadSim"></div>
			<p class="note">ตัวเลขความเร็ว ครั้งที่ถามหลังบ้าน และผลตอนหลังบ้านล่ม มาจาก bench/shop (wrk 64 การเชื่อมต่อ · 1 คอร์) ความเร็วเป็นค่าคร่าว ๆ เพราะตอนวัดเครื่องมีงานอื่น หน้านี้จำลองจากการวัด ไม่ได้ยิงโหลดจริงในเบราว์เซอร์ · <a href="https://github.com/Mikedev115/svelte-isr/tree/main/bench">วิธีวัดและโค้ดให้รันเอง</a></p>
		</section>

		<section class="wide" id="measured">
			<header class="shead">
				<p class="tag">Measured</p>
				<h2>ร้านเดียวกัน วัดกันตรง ๆ</h2>
				<p class="lead">ร้านค้า 12 สินค้าหน้าเดียวกัน สามแบบ วัดบนเน็ตมือถือช้าและตอนคนแห่เข้า ช่องตัวหนาคือค่าที่ดีที่สุด รวมถึงช่องที่เราแพ้</p>
			</header>
			<div class="scroll results-wrap">
				<table class="results">
					<thead>
						<tr>
							<td></td>
							<th scope="col">svelte-isr</th>
							<th scope="col">Next.js</th>
							<th scope="col">SvelteKit</th>
						</tr>
					</thead>
					<tbody>
						{#each rows as { label, cells } (label)}
							<tr>
								<th scope="row">{label}</th>
								{#each cells as { text, best, count }, index (index)}<td class={{ best }} data-count={count ? '' : undefined}>{text}</td>{/each}
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
			<p class="note">
				วัดด้วยรุ่น 0.2.1 ค่ากลางจาก 7 รอบ · ช่องที่มี ~ เป็นค่าคร่าว ๆ เพราะตอนวัดมีงานอื่นใช้ซีพียูเกือบเต็ม แต่เราเร็วกว่าอีกสองตัวครบทุกรอบ · SvelteKit ไม่มี ISR ในตัวเมื่อรันบนเซิร์ฟเวอร์เองจึงเรนเดอร์ทุกครั้ง — ในตารางนี้มันชนะเรื่องภาพขึ้นจอกับขนาดหน้า เพราะมี AVIF ส่วนรุ่น 0.2.1 ของเรามีแค่ WebP
				ตั้งแต่รุ่น 0.3 เราทำ AVIF ให้ด้วย รวมถึงรูปที่อัปโหลดทีหลัง วัดเรื่องนี้ใหม่ 12 รอบ <strong>ภาพขึ้นจอใน 924 ms ส่วน SvelteKit 1,256 ms เร็วกว่าครบทุกรอบ</strong> และทั้งหน้า 220 ต่อ 266 KB · <a href="https://github.com/Mikedev115/svelte-isr/tree/main/bench">วิธีวัดทั้งหมดและโค้ดให้รันเอง</a>
			</p>
		</section>

		<section class="wide" id="contract">
			<header class="shead">
				<p class="tag">Contract</p>
				<h2>ใช้กับหลังบ้านภาษาอะไรก็ได้</h2>
				<p class="lead">ไม่ต้องลงไลบรารีของเราฝั่งหลังบ้าน — หลังบ้านตอบ JSON แล้วบอกชื่อหน้าใน header เท่านี้</p>
			</header>
			<article class="part">
				<div class="part-text">
					<p>เห็น <code>X-Svelte-Page: Home</code> แล้ว <code>svelte-isr</code> เรนเดอร์ <code>web/pages/Home.svelte</code> ด้วยข้อมูลนั้น</p>
					<p>ถ้าไม่มี header นี้ คำตอบถูกส่งต่อไปตามเดิม ทั้ง API, ฟอร์ม, cookie, redirect, ไฟล์ดาวน์โหลด และ WebSocket</p>
					<p class="small">ออกแบบมาเพื่อ Svelte โดยตรง จึงไม่ต้องมี SvelteKit หรือ Node ตอนรัน — ตัวอย่างจริงในโปรเจกต์: ร้านเดียวกันด้วย Go, Python และ Rust (login, แก้ราคา, อัปโหลดรูป) ใช้หน้า Svelte ชุดเดียวกัน และผ่านเทสต์ชุดเดียวกัน</p>
					<p><a href="https://github.com/Mikedev115/svelte-isr/tree/main/backends">ดูโฟลเดอร์ backends/</a></p>
				</div>
				{@render source('Reply', 'คำตอบจากหลังบ้าน')}
			</article>
		</section>

		<section class="wide" id="choose">
			<header class="shead">
				<p class="tag">เลือก</p>
				<h2>แบบไหนเหมาะกับคุณ</h2>
			</header>
			<div class="choose">
				<div class="us">
					<h3>Svelte + svelte-isr</h3>
					<p>อยากได้หน้าเว็บ Svelte ที่โหลดไว แต่หลังบ้านเขียนภาษาอะไรก็ได้ หน้าเว็บคนดูเยอะแต่ข้อมูลเปลี่ยนไม่บ่อย เช่น ร้านค้า ข่าว บล็อก — มีเซิร์ฟเวอร์เครื่องเดียว</p>
				</div>
				<div>
					<h3>SvelteKit</h3>
					<p>อยากได้ Svelte แบบครบชุด เปลี่ยนหน้าโดยไม่โหลดใหม่ และขึ้น Vercel หรือ Cloudflare ได้ทันที ถ้าไม่แน่ใจ เริ่มตรงนี้</p>
				</div>
				<div>
					<h3>Next.js</h3>
					<p>ทีมเขียน React อยู่แล้ว หรือต้องใช้ไลบรารีที่มีแต่ใน React</p>
				</div>
			</div>
			<ul class="caveats">
				<li>svelte-isr ยังอยู่รุ่น 0.3 และยังไม่มีเว็บใหญ่ใช้จริง — ลองกับงานเล็กก่อน</li>
				<li>svelte-isr รันได้ตัวเดียว หน้าที่เก็บอยู่ในแรม (สำรองลงดิสก์ได้) ส่วนหลังบ้านมีกี่ตัวก็ได้</li>
				<li>เก็บไว้แจกได้เฉพาะหน้าที่ทุกคนเห็นเหมือนกัน — หลังบ้านจะไม่ได้รับ cookie ในหน้าเหล่านั้น</li>
				<li>ใช้ <code>await</code> ในคอมโพเนนต์ไม่ได้ ดึงข้อมูลในหลังบ้านแล้วส่งมา</li>
				<li>เปลี่ยนหน้าด้วยการโหลดหน้าใหม่ตามปกติ ไม่ใช่แบบแอปหน้าเดียว (SPA)</li>
				<li>ในหน้าที่ใช้ islands ส่วนที่ไม่ได้บอกว่าเป็น island กดไม่ได้</li>
				<li>ถ้ารับวิดีโอ 4K ต้องมีแรมอย่างน้อย 2 GB ให้ svelte-isr และยังไม่มีเพดานพื้นที่ดิสก์รวม</li>
				<li>ต้องมีเซิร์ฟเวอร์ของตัวเอง ขึ้นโฮสต์ที่รับแต่ไฟล์นิ่ง เช่น Cloudflare Pages ไม่ได้</li>
			</ul>
		</section>

		<section class="end">
			<div class="wide">
				<h2>เริ่มจากโฟลเดอร์เปล่า</h2>
				<p class="lead">หน้าแรกใช้ 4 ไฟล์ — เปิดด้วย <code>npm run dev</code> แก้ Home.svelte แล้วเห็นเลย ใช้กับหลังบ้านภาษาอะไรก็ได้ที่ตอบ JSON</p>
				<p class="actions">
					<a class="button" href="start.html">เริ่มต้นใช้งาน</a>
					<a class="button quiet" href="https://github.com/Mikedev115/svelte-isr">ดูโค้ดบน GitHub</a>
				</p>
				<nav aria-label="เอกสารทั้งหมด">
					{#each docs as { slug, title, summary } (slug)}
						<a href="{slug}.html"><b>{title}</b>{summary}</a>
					{/each}
				</nav>
			</div>
		</section>
	</main>
	<footer>ใช้ได้ฟรีภายใต้ <a href="https://github.com/Mikedev115/svelte-isr/blob/main/LICENSE">MIT license</a> · หน้านี้เขียนด้วย Svelte · ตัวอย่างทั้ง 3 ชิ้นใช้ JavaScript รวม {kb(script)} KB</footer>
</Frame>
