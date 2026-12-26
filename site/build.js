// Writes the whole site as plain files into dist/. Run it with `npm run build`.
import fs from 'node:fs';
import { gzipSync } from 'node:zlib';
import { Marked } from 'marked';
import { createHighlighter } from 'shiki';
import { build, createServer } from 'vite';

// core.autocrlf=true on Windows checks files out as CRLF; the frontmatter and
// code samples below are matched line by line against LF.
const read = (file) => fs.readFileSync(new URL(file, import.meta.url), 'utf8').replaceAll('\r\n', '\n');
const URL_BASE = 'https://mikedev115.github.io/svelte-isr/';

await build({ logLevel: 'warn' });
const manifest = JSON.parse(read('dist/manifest.json'));
const { file: script, css } = Object.values(manifest).find((chunk) => chunk.isEntry);
fs.rmSync(new URL('dist/manifest.json', import.meta.url));

const highlighter = await createHighlighter({
	themes: ['github-light-high-contrast', 'github-dark-high-contrast'],
	langs: ['html', 'http', 'ini', 'js', 'json', 'jsx', 'rust', 'sh', 'svelte', 'toml']
});
const highlight = (code, lang) =>
	highlighter
		.codeToHtml(code.trimEnd(), {
			lang: lang || 'text',
			themes: { light: 'github-light-high-contrast', dark: 'github-dark-high-contrast' },
			defaultColor: false
		})
		.replaceAll('\t', '  ');

const docs = fs
	.readdirSync(new URL('../docs', import.meta.url))
	.filter((file) => file.endsWith('.md'))
	.sort()
	.map((file) => {
		const [, meta, text] = /^---\n(.*?)\n---\n(.*)$/s.exec(read(`../docs/${file}`));
		const values = Object.fromEntries(meta.split('\n').map((line) => line.split(/: (.*)/s)));
		return { file, slug: slug(file), title: values.title, summary: values.summary, text };
	});

function slug(file) {
	return file.replace(/^\d+-/, '').replace(/\.md$/, '');
}

function markdown(text) {
	const headings = [];
	const marked = new Marked({
		renderer: {
			heading({ tokens, depth }) {
				const html = this.parser.parseInline(tokens);
				const id = `h${headings.length + 1}`;
				headings.push({ id, depth, text: html.replace(/<[^>]+>/g, '') });
				return `<h${depth} id="${id}"><a href="#${id}">${html}</a></h${depth}>\n`;
			},
			code({ text, lang = '' }) {
				const [name, title] = lang.split(/ title="(.*)"/);
				const caption = title ? `<figcaption>${title}</figcaption>` : '';
				return `<figure class="code">${caption}${highlight(text, name)}</figure>\n`;
			}
		},
		walkTokens(token) {
			if (token.type === 'link' && /^[\w-]+\.md/.test(token.href)) {
				token.href = token.href.replace(/^([\w-]+\.md)/, (file) => `${slug(file)}.html`);
			}
		}
	});
	const html = marked
		.parse(text)
		.replaceAll('<table>', '<div class="scroll" tabindex="0" role="region" aria-label="ตาราง"><table>')
		.replaceAll('</table>', '</table></div>');
	return { html, headings: headings.filter(({ depth }) => depth === 2) };
}

function write(file, { head, body }, { title, description }) {
	const url = URL_BASE + (file === 'index.html' ? '' : file);
	const html = `<!doctype html>
<html lang="th">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${title}</title>
<meta name="description" content="${description}">
<meta name="theme-color" content="#ff3e00">
<meta property="og:title" content="${title}">
<meta property="og:description" content="${description}">
<meta property="og:image" content="${URL_BASE}og.png">
<meta property="og:url" content="${url}">
<meta name="twitter:card" content="summary_large_image">
<link rel="canonical" href="${url}">
<link rel="icon" href="icon.svg">
${css.map((file) => `<link rel="stylesheet" href="${file}">`).join('\n')}
${body.includes('data-island') ? `<script type="module" src="${script}"></script>` : ''}
${head}
</head>
<body>
${body}
</body>
</html>
`;
	fs.writeFileSync(new URL(`dist/${file}`, import.meta.url), html);
}

const vite = await createServer({ server: { middlewareMode: true }, appType: 'custom', logLevel: 'warn' });
const { landing, doc: page } = await vite.ssrLoadModule('/src/server.js');

const sources = {
	Tasks: ['src/examples/Tasks.svelte', 'svelte'],
	React: ['../bench/size/react/App.jsx', 'jsx'],
	Reply: ['src/snippets/reply.http', 'http'],
	Config: ['src/snippets/vite.config.js', 'js'],
	Dev: ['src/snippets/dev.sh', 'sh']
};
if (read(sources.Tasks[0]) !== read('../bench/size/svelte/App.svelte')) {
	throw new Error('the page must show the code that bench/size measured');
}
const code = {};
const lines = {};
for (const [name, [file, lang]] of Object.entries(sources)) {
	const text = read(file);
	code[name] = highlight(text, lang);
	lines[name] = text.trim().split('\n').length;
}
const index = docs.map(({ file, slug, title, summary }) => ({ file, slug, title, summary }));
write(
	'index.html',
	landing({
		docs: index,
		code,
		lines,
		size: JSON.parse(read('../bench/size/results.json')),
		shop: JSON.parse(read('../bench/shop/results.json')),
		script: gzipSync(read(`dist/${script}`), { level: 9 }).length
	}),
	{
		title: 'svelte-isr — หน้า Svelte ที่โหลดไวขึ้น',
		description: 'ไลบรารีสำหรับ Svelte โดยตรง — เรนเดอร์หน้าเป็น HTML เก็บไว้แจกแบบ ISR แปลงรูปกับวิดีโอให้ ส่ง JavaScript แค่ 17 KB ต่อหน้า ไม่ต้องใช้ SvelteKit หรือ Node ตอนรัน'
	}
);
for (const { text, ...doc } of docs) {
	write(`${doc.slug}.html`, page({ doc, docs: index, ...markdown(text) }), {
		title: `${doc.title} · svelte-isr`,
		description: doc.summary
	});
}
await vite.close();
// GitHub Pages would otherwise leave out files that start with _
fs.writeFileSync(new URL('dist/.nojekyll', import.meta.url), '');
console.log(`${docs.length + 1} pages, ${fs.statSync(new URL(`dist/${script}`, import.meta.url)).size} B of JavaScript`);
