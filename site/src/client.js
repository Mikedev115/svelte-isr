import './site.css';
import './landing.css';
import { hydrate } from 'svelte';
import IsrSim from './IsrSim.svelte';
import LoadSim from './LoadSim.svelte';
import Tasks from './examples/Tasks.svelte';

// only the parts that move need JavaScript, the rest of the page is plain HTML
const islands = { IsrSim, LoadSim, Tasks };
for (const target of document.querySelectorAll('[data-island]')) {
	hydrate(islands[target.dataset.island], { target });
}

const still = matchMedia('(prefers-reduced-motion: reduce)').matches;

/** Counts the number inside an element's text from zero up to it, keeping ~, units and decimals. */
function countUp(el, duration = 1500) {
	const text = el.textContent;
	const match = /^(.*?)(~?[\d,]+(?:\.\d+)?)(.*)$/.exec(text);
	if (!match || still) return;
	const [, before, raw, after] = match;
	const end = Number(raw.replace(/[~,]/g, ''));
	if (!(end > 0)) return;
	const decimals = raw.includes('.') ? raw.split('.')[1].length : 0;
	const format = new Intl.NumberFormat('en-US', { minimumFractionDigits: decimals, maximumFractionDigits: decimals });
	const started = performance.now();
	const step = (now) => {
		const t = Math.min(1, (now - started) / duration);
		// linear, so the digits climb at one pace instead of flashing to the end
		el.textContent = before + (raw.startsWith('~') ? '~' : '') + format.format(end * t) + after;
		if (t < 1) requestAnimationFrame(step);
		else el.textContent = text;
	};
	requestAnimationFrame(step);
}

// how long this page took to show on the device that opened it, from the browser's own paint timing.
// The paint happens after this module runs the first time, so watch for the entry instead of reading once.
function showMeter(ms) {
	const meter = document.querySelector('[data-meter]');
	const value = meter.querySelector('[data-count]');
	const fill = meter.querySelector('[data-meter-fill]');
	meter.hidden = false;
	value.textContent = `${ms} ms`;
	countUp(value, 480);
	requestAnimationFrame(() => {
		fill.style.transform = `scaleX(${Math.min(ms, 1000) / 1000})`;
	});
}
try {
	const paint = performance.getEntriesByType('paint').find((entry) => entry.name === 'first-contentful-paint');
	if (paint && paint.startTime > 0) showMeter(Math.round(paint.startTime));
	else if (document.querySelector('[data-meter]')) {
		const observer = new PerformanceObserver((list) => {
			for (const entry of list.getEntries()) {
				if (entry.name !== 'first-contentful-paint') continue;
				observer.disconnect();
				showMeter(Math.round(entry.startTime));
			}
		});
		observer.observe({ type: 'paint', buffered: true });
	}
} catch {
	// no paint timing here: the meter stays hidden
}

// numbers in the spec card and the results tables count up when their block is on screen
if (!still && 'IntersectionObserver' in window) {
	const watcher = new IntersectionObserver(
		(entries) => {
			for (const entry of entries) {
				if (!entry.isIntersecting) continue;
				watcher.unobserve(entry.target);
				for (const el of entry.target.querySelectorAll('[data-count]')) countUp(el);
			}
		},
		{ threshold: 0.45 }
	);
	for (const group of document.querySelectorAll('.spec, .results')) watcher.observe(group);
}

// code blocks in the landing page are typed out when they scroll into view: a steady
// pace, not tied to how fast the wheel turns, so the visitor can watch each line being
// written. Each line is clipped from the left and an orange caret rides the tip; scrolling
// away pauses it and coming back resumes. Without this script (or with motion reduced)
// the code is simply all there.
const LIB = /(svelte-isr(?:\/vite)?|svelteIsr|\?island(?:=\w+)?|\bLong\b|\bislands\b|X-Svelte-Page|X-Isr-Tags|X-Isr-Expire|X-Isr-Refresh)/;

function markLibrary(figure, lines) {
	let marked = 0;
	for (const line of lines) {
		const walker = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
		const nodes = [];
		while (walker.nextNode()) nodes.push(walker.currentNode);
		for (const node of nodes) {
			const parts = node.textContent.split(LIB);
			if (parts.length === 1) continue;
			const fragment = document.createDocumentFragment();
			for (let i = 0; i < parts.length; i++) {
				if (!parts[i]) continue;
				if (i % 2) {
					const mark = document.createElement('mark');
					mark.className = 'lib';
					mark.textContent = parts[i];
					fragment.append(mark);
					marked++;
				} else fragment.append(parts[i]);
			}
			node.replaceWith(fragment);
		}
	}
	if (!marked) return;
	const caption = figure.querySelector('figcaption');
	if (!caption) return;
	const key = document.createElement('span');
	key.className = 'lib-key';
	key.textContent = 'ส่วนของ svelte-isr';
	caption.insertBefore(key, caption.lastElementChild);
}

function drawWriting(block) {
	let remaining = Math.floor(block.shown);
	let active = -1;
	let inside = 0;
	for (let i = 0; i < block.lines.length; i++) {
		const len = block.lengths[i];
		if (active < 0 && remaining < len) {
			active = i;
			inside = remaining;
		}
		const inLine = Math.min(remaining, len);
		block.lines[i].style.clipPath = inLine >= len ? '' : `inset(0 ${(1 - inLine / len) * 100}% 0 0)`;
		remaining -= inLine;
	}
	if (active < 0) {
		block.caret.hidden = true;
		return;
	}
	const line = block.lines[active];
	const frac = block.lengths[active] ? inside / block.lengths[active] : 0;
	block.caret.hidden = false;
	block.caret.style.top = `${line.offsetTop}px`;
	block.caret.style.left = `${line.offsetLeft + line.offsetWidth * frac}px`;
	block.caret.style.height = `${line.offsetHeight}px`;
}

const writing = [];
if (!still) {
	for (const figure of document.querySelectorAll('.landing .code')) {
		const pre = figure.querySelector('pre');
		const code = pre?.querySelector('code');
		const lines = code ? [...code.querySelectorAll('.line')] : [];
		if (!lines.length) continue;
		for (const node of [...code.childNodes]) if (node.nodeType === 3 && !node.textContent.trim()) node.remove();
		figure.classList.add('typed');
		markLibrary(figure, lines);
		const caret = document.createElement('i');
		caret.className = 'write-caret';
		caret.setAttribute('aria-hidden', 'true');
		caret.hidden = true;
		pre.append(caret);
		const lengths = lines.map((line) => line.textContent.length);
		const block = { figure, lines, lengths, caret, shown: 0, total: lengths.reduce((a, b) => a + b, 0) };
		for (const line of lines) line.style.clipPath = 'inset(0 100% 0 0)';
		writing.push(block);
	}
	if (writing.length) {
		// readable but brisk: about a line a second, typing only while the block is on screen
		const SPEED = 42;
		let running = false;
		let previous = 0;
		const step = (now) => {
			const delta = Math.min(0.1, (now - previous) / 1000);
			previous = now;
			let active = false;
			for (const block of writing) {
				if (block.shown >= block.total) continue;
				const rect = block.figure.getBoundingClientRect();
				if (rect.bottom <= 0) {
					// already scrolled past before it could type (a reload midway down the page)
					block.shown = block.total;
					drawWriting(block);
					continue;
				}
				const onScreen = rect.top < innerHeight * 0.85 && rect.bottom > innerHeight * 0.08;
				if (!onScreen) continue;
				block.shown = Math.min(block.total, block.shown + delta * SPEED);
				drawWriting(block);
				if (block.shown < block.total) active = true;
			}
			if (active) requestAnimationFrame(step);
			else running = false;
		};
		const start = () => {
			if (running) return;
			running = true;
			previous = performance.now();
			requestAnimationFrame(step);
		};
		if ('IntersectionObserver' in window) {
			const watcher = new IntersectionObserver(
				(entries) => {
					if (entries.some((entry) => entry.isIntersecting)) start();
				},
				{ threshold: 0.05 }
			);
			for (const block of writing) watcher.observe(block.figure);
		}
		addEventListener('scroll', start, { passive: true });
		start();
	}
}
