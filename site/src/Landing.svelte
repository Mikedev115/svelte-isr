<script>
	import { Image } from 'svelte-isr';
	import Frame from './Frame.svelte';
	import coffee from './coffee.json';

	let { docs, code, lines, size, shop, script } = $props();

	const kb = (bytes) => (bytes / 1000).toFixed(1);
	const largest = Math.max(...size.map(({ bytes }) => bytes));
	const names = { svelte: 'Svelte', vue: 'Vue', react: 'React' };
	const bytes = Object.fromEntries(size.map((row) => [row.name, row.bytes]));

	const number = (value) => value.toLocaleString('en-US');
	const ours = shop['svelte-isr'];
	const next = shop['Next.js'];
	const kit = shop['SvelteKit'];
	const rows = [
		['ภาพใหญ่สุดขึ้นจอ (LCP)', 'lcpMs', 'ms', 'low'],
		['ปุ่มกดได้', 'interactiveMs', 'ms', 'low'],
		['JavaScript ที่โหลด', 'scriptKB', 'KB', 'low'],
		['รวมทั้งหน้า', 'totalKB', 'KB', 'low'],
		['รับได้ต่อวินาที เมื่อใช้ 1 คอร์เท่ากัน', 'requestsPerSecondOneCore', 'ครั้ง', 'high'],
		['แรมหลังรับโหลดหนัก', 'memoryMB', 'MB', 'low'],
		['เปิดได้ตอนฐานข้อมูลล่ม', 'okInOutage', '', 'high']
	].map(([label, key, unit, better]) => {
		const values = [ours[key], next[key], kit[key]];
		const best = better === 'low' ? Math.min(...values) : Math.max(...values);
		return {
			label,
			cells: values.map((value) => ({
				best: value === best,
				text: key === 'okInOutage' ? (value === 1 ? 'ได้' : 'ไม่ได้') : `${number(Math.round(value))} ${unit}`
			}))
		};
	});
</script>

{#snippet source(name, title)}
	<figure class="code">
		<figcaption>{title} <span>{lines[name]} บรรทัด</span></figcaption>
		{@html code[name]}
	</figure>
{/snippet}

<Frame {docs}>
	<main id="main">
		<section class="hero">
			<div class="words">
				<h1>เขียนน้อยกว่า ส่งน้อยกว่า</h1>
				<p>
					Svelte คือ HTML ที่เติมสมองได้ แล้วแปลงเป็น JavaScript ตัวเล็กให้ตั้งแต่ตอน build
					(ขั้นตอนแปลงโค้ดก่อนขึ้นเว็บ) ส่วน svelte-isr ทำให้หน้านั้นเสิร์ฟจาก Rust ได้เร็ว
					โดยไม่ต้องมี Node บนเซิร์ฟเวอร์
				</p>
				<p class="actions">
					<a class="button" href="start.html">เริ่มใช้งาน</a>
					<a class="button quiet" href="svelte.html">เรียน Svelte ใน 10 นาที</a>
				</p>
			</div>
			<div class="pair">
				{@render source('Bill', 'Bill.svelte')}
				<div class="live">
					<p class="hint">โค้ดนี้กำลังทำงานอยู่ ลองเลื่อนดู</p>
					<div data-island="Bill"></div>
				</div>
			</div>
		</section>

		<section class="wide">
			<h2><span>งานเดียวกัน</span> React ส่งโค้ดมากกว่า {(bytes.react / bytes.svelte).toFixed(1)} เท่า</h2>
			<p class="lead">
				รายการสิ่งที่ต้องทำแบบเดียวกัน ใน Svelte แก้ตัวแปรตรงๆ แล้วหน้าจอเปลี่ยนตาม
				ไม่ต้องมีฟังก์ชันคู่สำหรับแก้ค่า และไม่ต้องสร้าง array ใหม่
			</p>
			<div class="versus">
				<div>
					{@render source('Tasks', 'Svelte')}
					<div class="live">
						<p class="hint">โค้ดข้างบนทำงานจริงตรงนี้</p>
						<div data-island="Tasks"></div>
					</div>
				</div>
				{@render source('React', 'React')}
			</div>
			<div class="bars">
				<h3>JavaScript ที่เบราว์เซอร์โหลด (gzip)</h3>
				<dl>
					{#each size as { name, bytes, version } (name)}
						<dt>{names[name]} <span>{version}</span></dt>
						<dd class={{ ours: name === 'svelte' }}>
							<i style:width="{(bytes / largest) * 100}%"></i><b>{kb(bytes)} KB</b>
						</dd>
					{/each}
				</dl>
				<p class="note">แอปใหญ่ขึ้น ช่องว่างจะแคบลง เพราะโค้ดของคุณเองก็โตขึ้นด้วย</p>
			</div>
		</section>

		<section class="wide split">
			<div>
				<h2><span>ของที่ React ต้องลงเพิ่ม</span> <span>Svelte มีให้แล้ว</span></h2>
				<p class="lead">
					แอนิเมชัน สไตล์ที่ไม่ชนกัน และตัวเก็บค่าส่วนกลาง มากับ Svelte ทั้งหมด
					ลองติ๊ก “ถูกสุดขึ้นก่อน” แล้วดูแต่ละแถวเลื่อนไปหาที่ของมัน
				</p>
				<div class="live"><div data-island="Menu"></div></div>
			</div>
			{@render source('Menu', 'Menu.svelte')}
		</section>

		<section class="band">
			<div class="wide">
				<h2><span>เร็วเหมือนไฟล์นิ่ง</span> <span>แต่ข้อมูลยังสด</span></h2>
				<p class="lead">
					svelte-isr ทำ ISR (เก็บหน้าที่เรนเดอร์แล้วไว้แจก แล้วทำหน้าใหม่เบื้องหลัง)
					ลองแก้ราคา หรือปิดฐานข้อมูล แล้วเปิดหน้าเว็บอีกครั้ง
				</p>
				<div class="sim" data-island="IsrSim"></div>
				<p class="note">แบบจำลองในเบราว์เซอร์ ใช้กฎเดียวกับโค้ดจริง เวลา 100 ms และ 0.4 ms มาจากการวัด demo</p>
			</div>
		</section>

		<section class="wide split photo">
			<div>
				<h2>โยนรูปอะไรมาก็ได้</h2>
				<p class="lead">
					HEIC จาก iPhone, PNG ก้อนใหญ่ หรือ TIFF กลายเป็น WebP หลายขนาดให้เอง
					วิดีโอกลายเป็น MP4 ที่เปิดได้ทุกเครื่อง แปลงบนเซิร์ฟเวอร์ของคุณ ไม่มีค่าบริการรายเดือน
				</p>
				<dl class="weights">
					<div><dt>ไฟล์เดิม PNG</dt><dd>467 KB</dd></div>
					<div><dt>ขนาดเท่าเดิม</dt><dd>31 KB</dd></div>
					<div><dt>สำหรับมือถือ</dt><dd>11 KB</dd></div>
				</dl>
				<a href="media.html">วิธีใช้รูปและวิดีโอ</a>
			</div>
			<figure>
				<Image image={coffee} alt="ถ้วยกาแฟบนโต๊ะ มองจากด้านบน" sizes="(min-width: 900px) 540px, 100vw" />
				<figcaption>รูปนี้ผ่าน svelte-isr มาแล้ว ถ่ายโดย Rachel Michetti (CC0)</figcaption>
			</figure>
		</section>

		<section class="wide">
			<h2>ร้านค้าเดียวกัน วัดกันตรงๆ</h2>
			<p class="lead">
				เราทำร้าน 12 สินค้าขึ้นมาสามแบบ แล้ววัดบนเน็ตมือถือช้าและตอนคนแห่เข้า ช่องที่ดีที่สุดเป็นตัวหนา
				รวมถึงช่องที่เราแพ้
			</p>
			<div class="scroll">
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
								{#each cells as { text, best }, index (index)}<td class={{ best }}>{text}</td>{/each}
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
			<p class="note">
				SvelteKit ไม่มี ISR ในตัวเมื่อรันบนเซิร์ฟเวอร์เอง จึงเรนเดอร์ทุกครั้ง ถ้าวาง CDN ไว้ข้างหน้าจะดีขึ้นมาก
				ส่วนหน้าของมันเบากว่าเพราะทำรูป AVIF ตั้งแต่ตอน build
				<a href="https://github.com/Mikedev115/svelte-isr/tree/main/bench">วิธีวัดทั้งหมดและโค้ดให้รันเอง</a>
			</p>
		</section>

		<section class="wide">
			<h2>แบบไหนเหมาะกับคุณ</h2>
			<div class="choose">
				<div class="us">
					<h3>Svelte + svelte-isr</h3>
					<p>อยากคุมเซิร์ฟเวอร์เอง ชอบ Rust หน้าเว็บคนดูเยอะแต่ข้อมูลเปลี่ยนไม่บ่อย เช่น ร้านค้า ข่าว บล็อก มีเซิร์ฟเวอร์เครื่องเดียว</p>
				</div>
				<div>
					<h3>SvelteKit</h3>
					<p>อยากได้ Svelte แบบครบชุด เปลี่ยนหน้าโดยไม่โหลดใหม่ และขึ้น Vercel หรือ Cloudflare ได้เลย ถ้าไม่แน่ใจ เริ่มตรงนี้</p>
				</div>
				<div>
					<h3>Next.js</h3>
					<p>ทีมเขียน React อยู่แล้ว หรือต้องใช้ไลบรารีที่มีแต่ใน React</p>
				</div>
			</div>
			<p class="note">svelte-isr ยังใหม่ รุ่น 0.1 และยังไม่มีเว็บใหญ่ใช้จริง ลองกับงานเล็กก่อน</p>
		</section>

		<section class="end">
			<h2>หน้าแรกของคุณใช้ไฟล์แค่ 6 ไฟล์</h2>
			<p class="actions">
				<a class="button" href="start.html">เริ่มใช้งาน</a>
				<a class="button quiet" href="https://github.com/Mikedev115/svelte-isr">ดูโค้ดบน GitHub</a>
			</p>
			<nav aria-label="เอกสารทั้งหมด">
				{#each docs as { slug, title, summary } (slug)}
					<a href="{slug}.html"><b>{title}</b>{summary}</a>
				{/each}
			</nav>
		</section>
	</main>
	<footer>ใช้ได้ฟรีภายใต้ <a href="https://github.com/Mikedev115/svelte-isr/blob/main/LICENSE">MIT license</a> · หน้านี้เขียนด้วย Svelte ตัวอย่างทั้ง 4 ชิ้นใช้ JavaScript รวม {kb(script)} KB</footer>
</Frame>
