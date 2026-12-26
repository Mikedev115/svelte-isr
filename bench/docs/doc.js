// The same documentation for the three sites. `small` is a usual page, and `large`
// a long reference, as one page.
const words =
	'the server keeps a rendered page and gives it to the next visitor while a new one is made in the background so that nobody waits for the database and every change shows at once when the tag of that page expires'.split(
		' '
	);

/** The same text each time, without looking the same. */
function writer(seed) {
	const next = () => (seed = (seed * 48271) % 2147483647);
	const sentence = (length) => {
		const text = Array.from({ length }, () => words[next() % words.length]).join(' ');
		return `${text[0].toUpperCase()}${text.slice(1)}.`;
	};
	return { next, sentence };
}

export function doc(size) {
	const sections = { small: 12, large: 900 }[size];
	if (!sections) return null;
	const { next, sentence } = writer(7);
	return {
		title: size === 'small' ? 'Getting started' : 'Complete reference',
		sections: Array.from({ length: sections }, (_, i) => ({
			id: `part-${i + 1}`,
			title: `${i + 1}. ${sentence(4).slice(0, -1)}`,
			paragraphs: [sentence(30), sentence(45)],
			items: Array.from({ length: 4 }, () => sentence(9)),
			code: `const page${i} = await render('${words[next() % words.length]}', { size: ${next() % 1000} });\nreturn page${i}.tag('part-${i}');`,
			rows: Array.from({ length: 3 }, () => [words[next() % words.length], String(next() % 100), sentence(6)])
		}))
	};
}
