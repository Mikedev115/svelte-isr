// The small JavaScript engine on the server knows no languages. Node knows all of
// them, so the build asks Node how the ones that the pages use write numbers and
// dates. js/intl.js works with the answers.
import fs from 'node:fs';

/** Finds the languages that the pages mention, and adds what js/intl.js needs. */
export function addLocales(extra, template) {
	return {
		name: 'svelte-isr:locales',
		generateBundle(_, bundle) {
			for (const chunk of Object.values(bundle)) {
				if (chunk.type !== 'chunk' || !chunk.isEntry) continue;
				const lang = template && /<html\b[^>]*\slang=["']?([\w-]+)/i.exec(fs.readFileSync(template, 'utf8'))?.[1];
				const names = new Set(['en-US', ...known([...extra, lang ?? 'en-US', ...mentioned(chunk.code)])]);
				const data = Object.fromEntries([...names].map((name) => [name, describe(name)]));
				// js/intl.js looks there
				chunk.code = `globalThis.svelteIsrLocales = ${JSON.stringify(data)};\n${chunk.code}`;
			}
		}
	};
}

function mentioned(code) {
	const withCountry = /(["'`])([a-z]{2,3}(?:-[A-Z][a-z]{3})?-(?:[A-Z]{2}|\d{3}))\1/g;
	const argument = /(?:\.toLocale\w*String|\bIntl\.\w+)\(\s*\[?\s*(["'`])([a-z]{2,3}(?:-\w+)*)\1/g;
	return [withCountry, argument].flatMap((pattern) => [...code.matchAll(pattern)].map((found) => found[2]));
}

function known(names) {
	return names.flatMap((name) => {
		try {
			return Intl.NumberFormat.supportedLocalesOf(name);
		} catch {
			return [];
		}
	});
}

export function describe(name) {
	return { ...numbers(name), ...dates(name), plural: plurals(name) };
}

const NUMBER = new Set(['integer', 'group', 'decimal', 'fraction']);

/** What stands before and after the digits. */
function around(parts) {
	const first = parts.findIndex(({ type }) => NUMBER.has(type));
	const last = parts.findLastIndex(({ type }) => NUMBER.has(type));
	const text = (list) => list.map(({ value }) => value).join('');
	return [text(parts.slice(0, first)), text(parts.slice(last + 1))];
}

function numbers(name) {
	const format = (options) => new Intl.NumberFormat(name, options);
	/** Around a positive and a negative number. */
	const pair = (options, n = 1) => [n, -n].map((n) => around(format(options).formatToParts(n)));
	const value = (type) => format({ minimumFractionDigits: 1 }).formatToParts(12345678.5).find((part) => part.type === type)?.value;
	const integers = format().formatToParts(123456789012).filter(({ type }) => type === 'integer');

	const code = pair({ style: 'currency', currency: 'XTS' });
	const currencies = {};
	const narrow = {};
	const digits = {};
	for (const currency of Intl.supportedValuesOf('currency')) {
		const plain = JSON.stringify(code).replaceAll('XTS', currency);
		const symbol = pair({ style: 'currency', currency });
		if (JSON.stringify(symbol) !== plain) currencies[currency] = symbol;
		const short = pair({ style: 'currency', currency, currencyDisplay: 'narrowSymbol' });
		if (JSON.stringify(short) !== JSON.stringify(symbol)) narrow[currency] = short;
		const size = format({ style: 'currency', currency }).resolvedOptions().maximumFractionDigits;
		if (size !== 2) digits[currency] = size;
	}

	// `[zeros to take away, before and after a positive one, and a negative one]`
	const compact = Array.from({ length: 15 }, (_, zeros) => {
		// not 1, for which some languages have a word of its own
		const n = 2 * 10 ** zeros;
		const options = { notation: 'compact' };
		const left = format(options).formatToParts(n).filter(({ type }) => type === 'integer');
		return [zeros + 1 - left.map(({ value }) => value).join('').length, ...pair(options, n)];
	});

	const zero = format({ useGrouping: false }).format(0);
	return {
		zero: zero === '0' ? undefined : [...format({ useGrouping: false }).format(9876543210)].reverse().join(''),
		decimal: value('decimal'),
		group: value('group') ?? '',
		// 12,34,567 in India
		groups: [integers.at(-1).value.length, integers.at(-2)?.value.length ?? 3],
		// Spanish starts with 10.000, not with 1.000
		groupFrom: format().formatToParts(1234).some(({ type }) => type === 'group') ? 4 : 5,
		number: pair(),
		plus: around(format({ signDisplay: 'always' }).formatToParts(1))[0],
		percent: pair({ style: 'percent' }, 0.01),
		code,
		currencies,
		narrow,
		digits,
		compact,
		nan: format().format(NaN)
	};
}

/** Integers behave the same in each hundred, but for a full million. */
function plurals(name) {
	const list = (type) => {
		const rules = new Intl.PluralRules(name, { type });
		const samples = [...Array(200).keys(), 1e6, 0.5, 1.5, 2.5];
		const letters = { zero: 'z', one: 'o', two: 't', few: 'f', many: 'm', other: '-' };
		return samples.map((n) => letters[rules.select(n)]).join('');
	};
	return { cardinal: list('cardinal'), ordinal: list('ordinal') };
}

// A Thursday, with a different number of digits in each field.
const SAMPLE = Date.UTC(2005, 1, 3, 4, 5, 6);

function dates(name) {
	const { calendar } = new Intl.DateTimeFormat(name).resolvedOptions();
	// the others count years and months in a way that needs tables
	const supported = calendar === 'gregory' || calendar === 'buddhist';
	const base = { timeZone: 'UTC', ...(supported ? {} : { calendar: 'gregory' }) };
	const parts = (options, time = SAMPLE) =>
		new Intl.DateTimeFormat(name, { ...base, ...options })
			.formatToParts(time)
			// browsers do this in `format`, for old scripts that look for a space
			.map(({ type, value }) => ({ type, value: value.replaceAll('\u202f', ' ') }));
	const word = (type, options, time) => parts(options, time).find((part) => part.type === type)?.value ?? '';
	const each = (count, make) => Array.from({ length: count }, (_, i) => make(i));
	const month = (options) => each(12, (i) => word('month', options, Date.UTC(2005, i, 3)));
	const weekday = (options) => each(7, (i) => word('weekday', options, Date.UTC(2005, 1, 6 + i)));

	const words = {
		// some languages write the month differently next to a day
		L: month({ month: 'long' }),
		S: month({ month: 'short' }),
		N: month({ month: 'narrow' }),
		l: month({ month: 'long', day: 'numeric' }),
		s: month({ month: 'short', day: 'numeric' }),
		w: weekday({ weekday: 'long' }),
		e: weekday({ weekday: 'short' }),
		n: weekday({ weekday: 'narrow' }),
		W: weekday({ weekday: 'long', month: 'short', day: 'numeric' }),
		E: weekday({ weekday: 'short', month: 'short', day: 'numeric' }),
		a: each(24, (i) => word('dayPeriod', { hour: 'numeric', hour12: true }, Date.UTC(2005, 1, 3, i))),
		// Chinese has a word for each part of the day
		b: each(24, (i) => word('dayPeriod', { timeStyle: 'short', hour12: true }, Date.UTC(2005, 1, 3, i)))
	};

	const era = word('era', { dateStyle: 'full' });
	const zero = new Intl.NumberFormat(name, { useGrouping: false }).format(0);
	const february = new Intl.NumberFormat(name, { minimumIntegerDigits: 2 }).format(2);
	/** `{y}`, `{MM}` and so on for what changes with the date. */
	const pattern = (options, near) =>
		parts(options)
			.map(({ type, value }) => {
				const two = value.length === 2 && value.startsWith(zero);
				if (type === 'literal' || (type === 'era' && value === era)) return value;
				if (type === 'year' || type === 'relatedYear') return value.length > 2 ? '{y}' : '{yy}';
				if (type === 'day') return two ? '{dd}' : '{d}';
				if (type === 'minute') return two ? '{mm}' : '{m}';
				if (type === 'second') return two ? '{ss}' : '{s}';
				if (type === 'dayPeriod') return value === words.a[4] ? '{a}' : '{b}';
				if (type === 'hour') {
					const at = (hour) => word('hour', options, Date.UTC(2005, 1, 3, hour)).padStart(2, zero);
					const from = at(13) !== at(1) ? 'H' : at(0) === zero + zero ? 'K' : 'h';
					return `{${two ? from + from : from}}`;
				}
				const names = type === 'month' ? near + 'lsLSN' : near ? 'WEwen' : 'wen';
				const at = type === 'month' ? 1 : 4;
				const found = [...names].find((kind) => words[kind]?.[at] === value);
				if (found) return `{${type === 'month' ? '#' : '@'}${found}}`;
				if (type === 'month' && (value === february || value === february.slice(1))) return two ? '{MM}' : '{M}';
				if (type !== 'month') return value;
				// yet another way to write it, which only this pattern has
				const list = Array.from({ length: 12 }, (_, i) => word('month', options, Date.UTC(2005, i, 3)));
				const same = Object.keys(words).find((kind) => String(words[kind]) === String(list));
				if (!same) words[`x${Object.keys(words).length}`] = list;
				return `{#${same ?? Object.keys(words).at(-1)}}`;
			})
			.join('');

	const patterns = [];
	/** Many of them are the same, so each is written down once. */
	const index = (text) => {
		if (!patterns.includes(text)) patterns.push(text);
		return patterns.indexOf(text);
	};

	const date = {};
	const D = { 0: undefined, n: 'numeric', 2: '2-digit', s: 'short', l: 'long', a: 'narrow' };
	for (const w of '0sla') {
		for (const y of '0n2') {
			for (const m of '0n2sla') {
				for (const d of '0n2') {
					if (w + y + m + d === '0000') continue;
					const near = m === 'l' ? (d === '0' ? 'L' : 'l') : m === 's' ? (d === '0' ? 'S' : 's') : 'N';
					date[w + y + m + d] = index(pattern({ weekday: D[w], year: D[y], month: D[m], day: D[d] }, near));
				}
			}
		}
	}
	const time = {};
	for (const h of '0n2') {
		for (const m of '0n2') {
			for (const s of '0n2') {
				for (const [twelve, hour12] of [['', undefined], ['t', true], ['f', false]]) {
					if (h + m + s === '000') continue;
					time[h + m + s + twelve] = index(pattern({ hour: D[h], minute: D[m], second: D[s], hour12 }, ''));
				}
			}
		}
	}

	/** How a date and a time go together. */
	const between = (m) => {
		const day = { year: 'numeric', month: D[m], day: 'numeric' };
		const clock = { hour: 'numeric', minute: 'numeric' };
		const [all, first, last] = [{ ...day, ...clock }, day, clock].map((options) => pattern(options, 'ls'));
		// some languages write the time first
		const text = all.replace(first, '[date]').replace(last, '[time]');
		return /\[date\].*\[time\]|\[time\].*\[date\]/.test(text) ? text : '[date] [time]';
	};
	const style = (dateStyle) => index(pattern({ dateStyle }, 'ls'));
	const names = ['full', 'long', 'medium', 'short'];
	const joined = (dateStyle, timeStyle) => pattern({ dateStyle, timeStyle }, 'ls');

	return {
		buddhist: calendar === 'buddhist' || undefined,
		words,
		patterns,
		date,
		time,
		styles: {
			date: Object.fromEntries(names.map((name) => [name, style(name)])),
			time: Object.fromEntries(['medium', 'short'].map((name) => [name, index(pattern({ timeStyle: name }, ''))])),
			both: Object.fromEntries(
				names.flatMap((date) => ['medium', 'short'].map((time) => [`${date} ${time}`, index(joined(date, time))]))
			)
		},
		join: Object.fromEntries(['n', 's', 'l'].map((m) => [m, between(m)]))
	};
}
