// What browsers and Node have, and a bare JavaScript engine does not. Runs before
// the pages. What the engine does have stays as it is.
((global) => {
	const { op_url_parse, op_url_set } = Deno.core.ops;
	const define = (name, value) => {
		if (name in global) return;
		Object.defineProperty(global, name, { value, writable: true, configurable: true });
	};

	// A page is sent as soon as it is rendered, so what is planned for later never
	// happens. In a browser it does.
	let timers = 0;
	const later = (callback) => {
		if (typeof callback !== 'function') throw new TypeError('the callback must be a function');
		return ++timers;
	};
	for (const name of ['setTimeout', 'setInterval', 'setImmediate']) define(name, later);
	for (const name of ['clearTimeout', 'clearInterval', 'clearImmediate']) define(name, () => {});

	class TextEncoder {
		get encoding() {
			return 'utf-8';
		}
		encode(text = '') {
			const bytes = [];
			// by code point, and half a surrogate pair becomes U+FFFD
			for (const character of String(text)) {
				let code = character.codePointAt(0);
				if (code >= 0xd800 && code <= 0xdfff) code = 0xfffd;
				if (code < 0x80) bytes.push(code);
				else if (code < 0x800) bytes.push(0xc0 | (code >> 6), 0x80 | (code & 63));
				else if (code < 0x10000) {
					bytes.push(0xe0 | (code >> 12), 0x80 | ((code >> 6) & 63), 0x80 | (code & 63));
				} else {
					bytes.push(0xf0 | (code >> 18), 0x80 | ((code >> 12) & 63));
					bytes.push(0x80 | ((code >> 6) & 63), 0x80 | (code & 63));
				}
			}
			return new Uint8Array(bytes);
		}
	}
	define('TextEncoder', TextEncoder);

	class TextDecoder {
		#fatal;
		#keep;
		constructor(label = 'utf-8', { fatal = false, ignoreBOM = false } = {}) {
			if (!/^\s*utf-?8\s*$/i.test(label)) throw new RangeError(`TextDecoder: ${label} is not supported here`);
			this.#fatal = fatal;
			this.#keep = ignoreBOM;
		}
		get encoding() {
			return 'utf-8';
		}
		decode(data = new Uint8Array()) {
			const bytes = ArrayBuffer.isView(data)
				? new Uint8Array(data.buffer, data.byteOffset, data.byteLength)
				: new Uint8Array(data);
			let text = '';
			for (let i = 0; i < bytes.length; ) {
				const first = bytes[i++];
				if (first < 0x80) {
					text += String.fromCharCode(first);
					continue;
				}
				let more = first >= 0xc2 && first <= 0xdf ? 1 : first >= 0xe0 && first <= 0xef ? 2 : first >= 0xf0 && first <= 0xf4 ? 3 : 0;
				let code = more ? first & (0x3f >> more) : -1;
				// the first of these tells too long, too large and surrogates apart
				let low = first === 0xe0 ? 0xa0 : first === 0xf0 ? 0x90 : 0x80;
				let high = first === 0xed ? 0x9f : first === 0xf4 ? 0x8f : 0xbf;
				for (; more; more--) {
					const next = bytes[i];
					if (next === undefined || next < low || next > high) {
						code = -1;
						break;
					}
					[low, high] = [0x80, 0xbf];
					code = (code << 6) | (next & 63);
					i++;
				}
				if (code < 0 && this.#fatal) throw new TypeError('the data is not valid UTF-8');
				text += code < 0 ? '\ufffd' : String.fromCodePoint(code);
			}
			return !this.#keep && text.charCodeAt(0) === 0xfeff ? text.slice(1) : text;
		}
	}
	define('TextDecoder', TextDecoder);

	const letters = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
	define('btoa', (text) => {
		text = String(text);
		let result = '';
		for (let i = 0; i < text.length; i += 3) {
			const codes = [text.charCodeAt(i), text.charCodeAt(i + 1), text.charCodeAt(i + 2)];
			if (codes.some((code) => code > 255)) throw new TypeError('btoa: a character is not Latin-1');
			const bits = (codes[0] << 16) | (codes[1] << 8) | codes[2];
			result += letters[bits >> 18] + letters[(bits >> 12) & 63];
			result += i + 1 < text.length ? letters[(bits >> 6) & 63] : '=';
			result += i + 2 < text.length ? letters[bits & 63] : '=';
		}
		return result;
	});
	define('atob', (text) => {
		text = String(text).replace(/[\t\n\f\r ]/g, '');
		if (text.length % 4 === 0) text = text.replace(/==?$/, '');
		if (text.length % 4 === 1 || /[^A-Za-z0-9+/]/.test(text)) throw new TypeError('atob: not valid base64');
		let result = '';
		let bits = 0;
		let size = 0;
		for (const letter of text) {
			bits = ((bits << 6) | letters.indexOf(letter)) & 0xffffff;
			size += 6;
			if (size >= 8) result += String.fromCharCode((bits >> (size -= 8)) & 255);
		}
		return result;
	});

	define('structuredClone', (value) => {
		const done = new Map();
		const copy = (value) => {
			if (typeof value === 'function' || typeof value === 'symbol') {
				throw new TypeError(`structuredClone: cannot copy ${String(value).slice(0, 80)}`);
			}
			if (typeof value !== 'object' || value === null) return value;
			if (done.has(value)) return done.get(value);
			const keep = (result) => (done.set(value, result), result);
			if (value instanceof Date) return keep(new Date(value));
			if (value instanceof RegExp) return keep(new RegExp(value.source, value.flags));
			if (value instanceof ArrayBuffer) return keep(value.slice(0));
			if (value instanceof DataView) return keep(new DataView(copy(value.buffer), value.byteOffset, value.byteLength));
			if (ArrayBuffer.isView(value)) {
				return keep(new value.constructor(copy(value.buffer), value.byteOffset, value.length));
			}
			if (value instanceof Map) {
				const map = keep(new Map());
				for (const [key, item] of [...value]) map.set(copy(key), copy(item));
				return map;
			}
			if (value instanceof Set) {
				const set = keep(new Set());
				for (const item of [...value]) set.add(copy(item));
				return set;
			}
			if (value instanceof Error) {
				const error = keep(Object.create(Object.getPrototypeOf(value)));
				for (const key of ['message', 'stack', 'cause']) {
					if (!Object.hasOwn(value, key)) continue;
					Object.defineProperty(error, key, { value: copy(value[key]), writable: true, configurable: true });
				}
				return error;
			}
			const result = keep(Array.isArray(value) ? new Array(value.length) : {});
			for (const key of Object.keys(value)) result[key] = copy(value[key]);
			return result;
		};
		return copy(value);
	});

	const encode = (text) =>
		encodeURIComponent(text.toWellFormed?.() ?? text)
			.replace(/[!'()~]/g, (character) => `%${character.charCodeAt(0).toString(16).toUpperCase()}`)
			.replaceAll('%20', '+');
	const decode = (text) => {
		text = text.replaceAll('+', ' ');
		if (!text.includes('%')) return text;
		try {
			return decodeURIComponent(text);
		} catch {
			// some of it is not valid: that stays, or becomes U+FFFD
			const bytes = [];
			for (let i = 0; i < text.length; i++) {
				const hex = text[i] === '%' && /^[0-9a-f]{2}$/i.test(text.slice(i + 1, i + 3));
				if (hex) bytes.push(parseInt(text.slice(i + 1, (i += 2) + 1), 16));
				else {
					const point = String.fromCodePoint(text.codePointAt(i));
					bytes.push(...new TextEncoder().encode(point));
					i += point.length - 1;
				}
			}
			return new TextDecoder('utf-8', { ignoreBOM: true }).decode(new Uint8Array(bytes));
		}
	};
	const read = (query) =>
		query
			.replace(/^\?/, '')
			.split('&')
			.filter(Boolean)
			.map((pair) => {
				const [name, ...value] = pair.split('=');
				return [decode(name), decode(value.join('='))];
			});

	/** Tells a `URL` that its parameters changed, and the other way around. */
	const linked = new WeakMap();
	const replace = new WeakMap();

	class URLSearchParams {
		#pairs = [];
		constructor(init = '') {
			replace.set(this, (query) => (this.#pairs = read(query)));
			if (init !== null && typeof init === 'object') {
				const entries = init[Symbol.iterator] ? [...init] : Object.entries(init);
				this.#pairs = entries.map((entry) => {
					const pair = [...entry];
					if (pair.length !== 2) throw new TypeError('URLSearchParams: each entry must be a name and a value');
					return pair.map(String);
				});
			} else this.#pairs = read(String(init));
		}
		#changed() {
			linked.get(this)?.(this.toString());
		}
		get size() {
			return this.#pairs.length;
		}
		append(name, value) {
			this.#pairs.push([String(name), String(value)]);
			this.#changed();
		}
		delete(name, value) {
			this.#pairs = this.#pairs.filter(
				(pair) => pair[0] !== String(name) || (value !== undefined && pair[1] !== String(value))
			);
			this.#changed();
		}
		get(name) {
			return this.#pairs.find((pair) => pair[0] === String(name))?.[1] ?? null;
		}
		getAll(name) {
			return this.#pairs.filter((pair) => pair[0] === String(name)).map((pair) => pair[1]);
		}
		has(name, value) {
			return this.#pairs.some(
				(pair) => pair[0] === String(name) && (value === undefined || pair[1] === String(value))
			);
		}
		set(name, value) {
			const first = this.#pairs.find((pair) => pair[0] === String(name));
			if (first) {
				first[1] = String(value);
				this.#pairs = this.#pairs.filter((pair) => pair === first || pair[0] !== first[0]);
			} else this.#pairs.push([String(name), String(value)]);
			this.#changed();
		}
		sort() {
			this.#pairs.sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
			this.#changed();
		}
		forEach(callback, self) {
			for (const [name, value] of this) callback.call(self, value, name, this);
		}
		*entries() {
			for (let i = 0; i < this.#pairs.length; i++) yield [...this.#pairs[i]];
		}
		*keys() {
			for (const [name] of this.entries()) yield name;
		}
		*values() {
			for (const [, value] of this.entries()) yield value;
		}
		[Symbol.iterator]() {
			return this.entries();
		}
		toString() {
			return this.#pairs.map(([name, value]) => `${encode(name)}=${encode(value)}`).join('&');
		}
		get [Symbol.toStringTag]() {
			return 'URLSearchParams';
		}
	}
	define('URLSearchParams', URLSearchParams);

	const NAMES = ['href', 'origin', 'protocol', 'username', 'password', 'host', 'hostname', 'port', 'pathname', 'search', 'hash'];

	class URL {
		#parts;
		#params;
		constructor(href, base) {
			this.#parts = op_url_parse(String(href), base === undefined ? null : String(base));
			if (!this.#parts) throw new TypeError(`Invalid URL: ${href}`);
		}
		static canParse(href, base) {
			return !!op_url_parse(String(href), base === undefined ? null : String(base));
		}
		static parse(href, base) {
			return URL.canParse(href, base) ? new URL(href, base) : null;
		}
		static {
			NAMES.forEach((name, i) => {
				Object.defineProperty(URL.prototype, name, {
					enumerable: true,
					configurable: true,
					get() {
						return this.#parts[i];
					},
					set:
						name === 'origin'
							? undefined
							: function (value) {
									const parts =
										name === 'href'
											? op_url_parse(String(value), null)
											: op_url_set(this.#parts[0], name, String(value));
									if (!parts) throw new TypeError(`Invalid URL: ${value}`);
									this.#parts = parts;
									if (this.#params && (name === 'href' || name === 'search')) {
										replace.get(this.#params)(this.search);
									}
								}
				});
			});
		}
		get searchParams() {
			if (!this.#params) {
				this.#params = new URLSearchParams(this.search);
				linked.set(this.#params, (query) => {
					this.#parts = op_url_set(this.#parts[0], 'search', query);
				});
			}
			return this.#params;
		}
		toString() {
			return this.#parts[0];
		}
		toJSON() {
			return this.#parts[0];
		}
		get [Symbol.toStringTag]() {
			return 'URL';
		}
	}
	define('URL', URL);
})(globalThis);
