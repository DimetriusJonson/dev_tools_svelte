

// Bash ANSI-C quoting (`$'…'`) turns these escapes back into characters, and
// browsers emit it for "Copy as cURL (bash)" whenever an argument has line breaks.
const ANSI_C_ESCAPES: Record<string, string> = {
	n: '\n',
	r: '\r',
	t: '\t',
	a: '\u0007',
	b: '\u0008',
	f: '\u000C',
	v: '\u000B',
	e: '\u001B',
	'\\': '\\',
	"'": "'",
	'"': '"',
	'?': '?',
	'$': '$'
};

interface EscapeDecoding {
	text: string;
	/** Index of the first character after the escape sequence. */
	next: number;
}

function decodeAnsiCEscape(input: string, start: number): EscapeDecoding {
	const char = input[start];
	if (char === '\n' || char === '\r') return { text: '', next: start + 1 };

	const hexLength = char === 'x' ? 2 : char === 'u' ? 4 : char === 'U' ? 8 : 0;
	if (hexLength > 0) {
		// Bash takes one to N hex digits, so `\u41` and `\x4A` name a character, and no
		// digits at all leaves the escape literal.
		const digits = new RegExp(`^[0-9a-fA-F]{1,${hexLength}}`).exec(input.slice(start + 1))?.[0] ?? '';
		const code = Number.parseInt(digits, 16);
		if (digits && Number.isFinite(code) && code <= 0x10ffff) {
			// A lone surrogate names no character: `String.fromCodePoint` throws for it.
			if (code < 0xd800 || code > 0xdfff) {
				return { text: String.fromCodePoint(code), next: start + 1 + digits.length };
			}
		}
		return { text: `\\${char}`, next: start + 1 };
	}

	if (char >= '0' && char <= '7') {
		const digits = /^[0-7]{1,3}/.exec(input.slice(start))?.[0] ?? '';
		const code = Number.parseInt(digits, 8);
		// Bash drops a NUL byte instead of putting it in the argument.
		return { text: code > 0 ? String.fromCharCode(code) : '', next: start + digits.length };
	}

	const simple = ANSI_C_ESCAPES[char];
	if (simple !== undefined) return { text: simple, next: start + 1 };
	return { text: `\\${char}`, next: start + 1 };
}

// POSIX double quotes keep the backslash except in front of these.
const DOUBLE_QUOTE_ESCAPES = new Set(['$', '`', '"', '\\', '\n', '\r']);

export function tokenizeCurl(input: string): string[] {
	const tokens: string[] = [];
	let current = '';
	// A quoted argument is a token even when it is empty, so `-H ''` does not shift
	// the following argument into its place.
	let started = false;
	let quote: 'single' | 'double' | 'ansi' | null = null;

	const flush = () => {
		if (started) tokens.push(current);
		current = '';
		started = false;
	};

	for (let index = 0; index < input.length; index += 1) {
		const char = input[index];

		if (quote === 'single') {
			if (char === "'") quote = null;
			else current += char;
			continue;
		}

		if (quote === 'ansi') {
			if (char === "'") {
				quote = null;
				continue;
			}
			if (char === '\\' && index + 1 < input.length) {
				const decoded = decodeAnsiCEscape(input, index + 1);
				current += decoded.text;
				index = decoded.next - 1;
				continue;
			}
			current += char;
			continue;
		}

		if (quote === 'double') {
			if (char === '"') {
				quote = null;
				continue;
			}
			if (char === '\\' && DOUBLE_QUOTE_ESCAPES.has(input[index + 1] ?? '')) {
				index += 1;
				const next = input[index];
				// `\<newline>` inside quotes is a line continuation, not a character.
				if (next !== '\n' && next !== '\r') current += next;
				continue;
			}
			current += char;
			continue;
		}

		if (char === "'") {
			quote = 'single';
			started = true;
			continue;
		}
		if (char === '"') {
			quote = 'double';
			started = true;
			continue;
		}
		if (char === '$' && (input[index + 1] === "'" || input[index + 1] === '"')) {
			// `$'…'` is bash ANSI-C quoting; `$"…"` is locale quoting and escapes
			// like a double-quoted Windows argument.
			quote = input[index + 1] === "'" ? 'ansi' : 'double';
			started = true;
			index += 1;
			continue;
		}
		if (char === '\\' && index + 1 < input.length) {
			index += 1;
			current += input[index];
			started = true;
			continue;
		}
		if (/\s/.test(char)) {
			flush();
			continue;
		}
		current += char;
		started = true;
	}

	flush();
	return tokens;
}
