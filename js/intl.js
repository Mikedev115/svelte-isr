// `toLocaleString` and `Intl` for the JavaScript engine on the server, which has
// neither. js/locales.js fills in how each language does it, from Node.

/** @type {Record<string, any>} */
let languages = globalThis.svelteIsrLocales;

/** For the tests, which compare this with the real thing. */
export function use(data) {
	languages = data;
	return { DateTimeFormat, NumberFormat, PluralRules };
}

const warned = new Set();
function warn(text) {
	if (warned.has(text)) return;
	warned.add(text);
	console.warn(`svelte-isr: ${text}`);
}

function find(locales) {
	const wanted = (Array.isArray(locales) ? locales : [locales ?? 'en-US']).map(String);
	const names = Object.keys(languages);
	for (const name of wanted) {
		if (languages[name]) return name;
		const language = name.split('-')[0];
		const near = names.find((name) => name.split('-')[0] === language);
		if (near) return near;
	}
	if (wanted.length) {
		warn(`numbers and dates in "${wanted[0]}" look American, add locales: ['${wanted[0]}'] to svelteIsr() in vite.config.js`);
	}
	return 'en-US';
}

/** Uses the digits of the language, such as Arabic ones. */
const digits = (language, text) => (language.zero ? text.replace(/\d/g, (digit) => language.zero[digit]) : text);

/** `[digits, how many of them are before the point]`, exactly as the number is written. */
function split(value) {
	const [, whole, fraction = '', exponent = '0'] = /^(\d+)(?:\.(\d+))?(?:e([+-]\d+))?$/.exec(String(value));
	let point = whole.length + Number(exponent);
	let all = whole + fraction;
	if (point <= 0) {
		all = '0'.repeat(1 - point) + all;
		point = 1;
	}
	return [all.padEnd(point, '0'), point];
}

/** Rounds half away from zero, on the decimal digits. */
function round([all, point], fraction) {
	const end = point + fraction;
	if (end >= all.length) return [all, point];
	if (end < 0) return ['0', 1];
	const up = all[end] >= '5';
	let kept = all.slice(0, end) || '0';
	if (end === 0) return [up ? '1' : '0', 1];
	if (up) {
		const next = String(BigInt(kept) + 1n).padStart(kept.length, '0');
		if (next.length > kept.length) point++;
		kept = next;
	}
	return [kept, point];
}

class NumberFormat {
	#language;
	#locale;
	#options;

	constructor(locales, options = {}) {
		options ??= {};
		this.#locale = find(locales);
		this.#language = languages[this.#locale];
		const { style = 'decimal', notation = 'standard' } = options;
		const currency = options.currency && String(options.currency).toUpperCase();
		if (style === 'currency' && !currency) throw new TypeError('Currency code is required with currency style.');
		for (const [name, value, known] of [
			['style', style, ['decimal', 'percent', 'currency']],
			['notation', notation, ['standard', 'compact']],
			['compactDisplay', options.compactDisplay ?? 'short', ['short']],
			['currencyDisplay', options.currencyDisplay ?? 'symbol', ['symbol', 'narrowSymbol', 'code']],
			['currencySign', options.currencySign ?? 'standard', ['standard']],
			['signDisplay', options.signDisplay ?? 'auto', ['auto', 'never', 'always', 'exceptZero', 'negative']],
			['roundingMode', options.roundingMode ?? 'halfExpand', ['halfExpand']]
		]) {
			if (!known.includes(value)) warn(`Intl.NumberFormat on the server ignores ${name}: '${value}'`);
		}

		const compact = notation === 'compact';
		const size = style === 'currency' && !compact ? (this.#language.digits[currency] ?? 2) : 0;
		let { minimumFractionDigits: min, maximumFractionDigits: max } = options;
		const usual = style === 'decimal' && !compact ? 3 : size;
		if (min === undefined && max !== undefined) min = Math.min(size, max);
		min ??= size;
		max ??= Math.max(min, usual);
		if (!(min >= 0 && max <= 100 && min <= max)) throw new RangeError('maximumFractionDigits value is out of range.');

		this.#options = {
			style,
			notation,
			currency,
			currencyDisplay: options.currencyDisplay ?? 'symbol',
			signDisplay: options.signDisplay ?? 'auto',
			useGrouping: options.useGrouping ?? (compact ? 'min2' : 'auto'),
			minimumIntegerDigits: options.minimumIntegerDigits ?? 1,
			minimumFractionDigits: min,
			maximumFractionDigits: max,
			minimumSignificantDigits: options.minimumSignificantDigits,
			maximumSignificantDigits: options.maximumSignificantDigits,
			// 1.2K, 12K and 123K
			rough:
				compact &&
				options.minimumFractionDigits === undefined &&
				options.maximumFractionDigits === undefined &&
				options.minimumSignificantDigits === undefined &&
				options.maximumSignificantDigits === undefined
		};
		// so that `numbers.map(format)` works
		this.format = this.format.bind(this);
	}

	#round(number) {
		const options = this.#options;
		const least = options.minimumSignificantDigits;
		const most = options.maximumSignificantDigits ?? (least === undefined ? undefined : 21);
		const first = number[0].search(/[1-9]/);
		/** How many digits after the point leave so many that count. */
		const after = (count, [all, point] = number) => count - point + Math.max(0, all.search(/[1-9]/));
		let result;
		let shortest;
		if (most !== undefined) {
			const places = first < 0 ? 0 : after(most);
			result = places >= 0 ? round(number, places) : [round(number, places)[0].padEnd(number[1], '0'), number[1]];
			if (places < 0) {
				const [kept, point] = round(number, places);
				result = [kept.padEnd(kept.length - places, '0'), point];
			}
			shortest = first < 0 ? (least ?? 1) - 1 : Math.max(0, after(least ?? 1, result));
		} else if (options.rough) {
			result = round(number, first < 0 ? 0 : Math.max(0, after(2)));
			shortest = 0;
		} else {
			result = round(number, options.maximumFractionDigits);
			shortest = options.minimumFractionDigits;
		}
		const [all, point] = result;
		const whole = all.slice(0, point).replace(/^0+(?=\d)/, '');
		return [whole, all.slice(point).replace(/0+$/, '').padEnd(shortest, '0')];
	}

	format(value) {
		const language = this.#language;
		const options = this.#options;
		if (typeof value !== 'bigint') value = Number(value);
		const negative = value < 0 || Object.is(value, -0);
		let size = negative ? -value : value;
		let around;
		if (options.style === 'percent') around = language.percent;
		else if (options.style === 'currency') {
			const { currency, currencyDisplay } = options;
			const code = JSON.parse(JSON.stringify(language.code).replaceAll('XTS', currency));
			around = language.currencies[currency] ?? code;
			if (currencyDisplay === 'narrowSymbol') around = language.narrow[currency] ?? around;
			if (currencyDisplay === 'code') around = code;
		} else around = language.number;

		let text;
		let suffix = '';
		let zero = false;
		if (Number.isNaN(size)) text = language.nan;
		else if (size === Infinity) text = '∞';
		else {
			let number = split(size);
			if (options.style === 'percent') number = split(shift(number, 2));
			if (options.notation === 'compact') {
				let step = this.#step(number);
				let moved = this.#round(split(shift(number, -step[0])));
				// 999,999 is 1M, not 1000K
				const after = this.#step(split(shift(split(moved.join('.').replace(/\.$/, '')), step[0])));
				if (after[0] !== step[0]) {
					step = after;
					moved = this.#round(split(shift(number, -step[0])));
				}
				number = moved;
				if (options.style === 'decimal') around = step.slice(1);
				else suffix = step[1][1];
			} else number = this.#round(number);
			let [whole, fraction] = number;
			zero = !/[1-9]/.test(whole + fraction);
			whole = this.#group(whole.padStart(options.minimumIntegerDigits, '0'));
			text = digits(language, fraction ? whole + language.decimal + fraction : whole);
		}

		const sign = options.signDisplay;
		const minus = negative && sign !== 'never' && !(zero && (sign === 'exceptZero' || sign === 'negative'));
		const [before, after] = around[minus ? 1 : 0];
		const plus = !minus && (sign === 'always' || (sign === 'exceptZero' && !zero && !Number.isNaN(size)));
		return (plus ? language.plus : '') + before + text + suffix + after;
	}

	#step([all, point]) {
		const first = all.search(/[1-9]/);
		const zeros = first < 0 ? 0 : Math.min(14, Math.max(0, point - first - 1));
		return this.#language.compact[zeros];
	}

	#group(whole) {
		const { group, groups, groupFrom } = this.#language;
		const { useGrouping } = this.#options;
		const from = useGrouping === 'min2' ? 5 : useGrouping === 'always' || useGrouping === true ? 4 : groupFrom;
		if (useGrouping === false || useGrouping === 'false' || whole.length < from) return whole;
		const [last, others] = groups;
		const parts = [whole.slice(-last)];
		for (let end = whole.length - last; end > 0; end -= others) parts.unshift(whole.slice(Math.max(0, end - others), end));
		return parts.join(group);
	}

	formatToParts(value) {
		warn('Intl.NumberFormat.formatToParts gives one part on the server');
		return [{ type: 'literal', value: this.format(value) }];
	}
	resolvedOptions() {
		const { rough, ...options } = this.#options;
		return { locale: this.#locale, numberingSystem: 'latn', ...options };
	}
	static supportedLocalesOf = supported;
}

/** The digits with the point moved, as text. */
function shift([all, point], by) {
	point += by;
	if (point <= 0) return `0.${'0'.repeat(-point)}${all}`;
	all = all.padEnd(point, '0');
	return all.length > point ? `${all.slice(0, point)}.${all.slice(point)}` : all;
}

function supported(locales) {
	return [locales ?? []].flat().filter((name) => languages[name]);
}

const FIELDS = { numeric: 'n', '2-digit': '2', short: 's', long: 'l', narrow: 'a' };
/** What the engine does know: the fields of a moment in a time zone. */
const Native = typeof Intl === 'undefined' ? undefined : Intl.DateTimeFormat;

class DateTimeFormat {
	#language;
	#locale;
	#pattern;
	#zone;

	constructor(locales, options = {}, usual = 'date') {
		options ??= {};
		this.#locale = find(locales);
		const language = (this.#language = languages[this.#locale]);
		this.#zone = options.timeZone;
		if (this.#zone !== undefined) fields(0, this.#zone);
		for (const name of ['era', 'timeZoneName', 'fractionalSecondDigits', 'dayPeriod']) {
			if (options[name] !== undefined) warn(`Intl.DateTimeFormat on the server ignores ${name}`);
		}
		let { dateStyle, timeStyle, hour12 } = options;
		if (options.hourCycle && hour12 === undefined) hour12 = /^h1/.test(options.hourCycle);

		if (dateStyle || timeStyle) {
			if (timeStyle === 'full' || timeStyle === 'long') {
				warn(`Intl.DateTimeFormat on the server has no name for the time zone, timeStyle: '${timeStyle}' becomes 'medium'`);
				timeStyle = 'medium';
			}
			const { date, time, both } = language.styles;
			this.#pattern =
				language.patterns[dateStyle && timeStyle ? both[`${dateStyle} ${timeStyle}`] : dateStyle ? date[dateStyle] : time[timeStyle]];
			if (this.#pattern === undefined) throw new RangeError('Value out of range for Intl.DateTimeFormat options');
			return;
		}

		let { weekday, year, month, day, hour, minute, second } = options;
		const noDate = !weekday && !year && !month && !day;
		const noTime = !hour && !minute && !second;
		if (noDate && (usual === 'time' ? false : noTime || usual === 'date only')) year = month = day = 'numeric';
		if (noTime && (usual === 'all' ? noDate : usual === 'time')) hour = minute = second = 'numeric';
		const letters = (...values) => values.map((value) => FIELDS[value] ?? '0').join('');
		const date = letters(weekday, year, month, day);
		const time = letters(hour, minute, second);
		const twelve = hour12 === undefined ? '' : hour12 ? 't' : 'f';
		const calendar = language.patterns[language.date[date]];
		const clock = language.patterns[language.time[time + twelve]];
		const join = language.join[FIELDS[month]] ?? language.join.n;
		this.#pattern = calendar && clock ? join.replace('[date]', () => calendar).replace('[time]', () => clock) : (calendar ?? clock);
		this.format = this.format.bind(this);
	}

	format(value) {
		const time = value === undefined ? Date.now() : Number(value);
		if (!Number.isFinite(time)) throw new RangeError('Invalid time value');
		const at = fields(time, this.#zone);
		const { words, buddhist } = this.#language;
		const year = buddhist ? at.year + 543 : at.year;
		const two = (number) => String(number).padStart(2, '0');
		const twelve = at.hour % 12 || 12;
		const values = {
			y: year,
			yy: two(year % 100),
			M: at.month,
			MM: two(at.month),
			d: at.day,
			dd: two(at.day),
			H: at.hour,
			HH: two(at.hour),
			h: twelve,
			hh: two(twelve),
			K: at.hour % 12,
			KK: two(at.hour % 12),
			m: at.minute,
			mm: two(at.minute),
			s: at.second,
			ss: two(at.second)
		};
		return this.#pattern.replace(/\{([#@]?)(\w+)\}/g, (_, kind, name) => {
			if (kind === '#') return words[name][at.month - 1];
			if (kind === '@') return words[name][at.weekday];
			if (name === 'a' || name === 'b') return words[name][at.hour];
			return digits(this.#language, String(values[name]));
		});
	}
	formatToParts(value) {
		warn('Intl.DateTimeFormat.formatToParts gives one part on the server');
		return [{ type: 'literal', value: this.format(value) }];
	}
	resolvedOptions() {
		return {
			locale: this.#locale,
			calendar: this.#language.buddhist ? 'buddhist' : 'gregory',
			numberingSystem: 'latn',
			timeZone: this.#zone ?? 'UTC'
		};
	}
	static supportedLocalesOf = supported;
}

/** Without a time zone, the one of the server. */
function fields(time, zone) {
	const date = new Date(time);
	if (zone === undefined) {
		return {
			year: date.getFullYear(),
			month: date.getMonth() + 1,
			day: date.getDate(),
			weekday: date.getDay(),
			hour: date.getHours(),
			minute: date.getMinutes(),
			second: date.getSeconds()
		};
	}
	const options = { timeZone: zone, year: 'numeric', month: 'numeric', day: 'numeric', hour: 'numeric', minute: 'numeric', second: 'numeric', hourCycle: 'h23' };
	const at = {};
	for (const { type, value } of new Native('en-US', options).formatToParts(time)) at[type] = Number(value);
	const { year, month, day, hour, minute, second } = at;
	return { year, month, day, hour, minute, second, weekday: new Date(Date.UTC(year, month - 1, day)).getUTCDay() };
}

const CATEGORIES = { z: 'zero', o: 'one', t: 'two', f: 'few', m: 'many' };

class PluralRules {
	#locale;
	#type;
	constructor(locales, { type = 'cardinal' } = {}) {
		this.#locale = find(locales);
		this.#type = type;
	}
	select(value) {
		const n = Math.abs(Number(value));
		const list = languages[this.#locale].plural[this.#type];
		const integer = Number.isInteger(n);
		const at = integer ? (n < 200 ? n : n % 1e6 === 0 ? 200 : 100 + (n % 100)) : n < 1 ? 201 : n < 2 ? 202 : 203;
		return CATEGORIES[list[at]] ?? 'other';
	}
	resolvedOptions() {
		return { locale: this.#locale, type: this.#type };
	}
	static supportedLocalesOf = supported;
}

function install(global) {
	const define = (target, name, value) =>
		Object.defineProperty(target, name, { value, writable: true, configurable: true });
	if (!global.Intl) define(global, 'Intl', {});
	/** These can be called without `new`. */
	const callable = (Class) =>
		new Proxy(Class, { apply: (_, self, [locales, options]) => new Class(locales, options) });
	define(Intl, 'NumberFormat', callable(NumberFormat));
	define(Intl, 'DateTimeFormat', callable(DateTimeFormat));
	define(Intl, 'PluralRules', PluralRules);
	for (const name of ['RelativeTimeFormat', 'ListFormat', 'DisplayNames', 'DurationFormat']) {
		// better than a text that is wrong in every language
		define(Intl, name, function () {
			throw new Error(`Intl.${name} does not work on the server, make the text in the backend or in $effect`);
		});
	}
	const number = function (locales, options) {
		return new NumberFormat(locales, options).format(this.valueOf());
	};
	define(Number.prototype, 'toLocaleString', number);
	define(BigInt.prototype, 'toLocaleString', number);
	for (const [name, usual] of [['toLocaleString', 'all'], ['toLocaleDateString', 'date only'], ['toLocaleTimeString', 'time']]) {
		define(Date.prototype, name, function (locales, options) {
			return Number.isNaN(this.getTime()) ? 'Invalid Date' : new DateTimeFormat(locales, options, usual).format(this);
		});
	}
}

/** An engine that does know languages needs none of this. */
const missing = () => new Intl.PluralRules('en-US').select(1) !== 'one';
if (languages && (typeof Intl === 'undefined' || missing())) install(globalThis);
