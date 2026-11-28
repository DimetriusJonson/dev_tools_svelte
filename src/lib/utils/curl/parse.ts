import { tokenizeCurl } from "./tokenize";
import { filenameFromDisposition, getHeader } from "../http/headers";
import { parseForm } from "../http/query";
import { bodyTypeFromContentType, defaultContentType, basenameOf } from "../http/content-type";
import type { BodyType, ParsedCurl, RestFileRow, RestProperty } from "../http/types";
function splitHeader(value: string): RestProperty | null {
	const separator = value.indexOf(':');
	if (separator < 0) return null;
	const name = value.slice(0, separator).trim();
	const headerValue = value.slice(separator + 1).trim();
	return name ? { name, value: headerValue } : null;
}

function sniffBodyType(body: string): BodyType {
	const trimmed = body.trim();
	if (!trimmed) return 'text';
	if (trimmed.startsWith('{') || trimmed.startsWith('[')) {
		try {
			JSON.parse(trimmed);
			return 'json';
		} catch {
			/* keep looking */
		}
	}
	if (trimmed.startsWith('<')) return 'xml';
	return 'text';
}

// Exporters that are not shell-correct wrap the payload in plain quotes and still
// escape it (`\"`, `\n`), so the shell would send the backslashes literally. Only
// these sequences mark a value as escaped; `\u` is excluded because JSON bodies use
// it as real content.
const ESCAPED_PAYLOAD = /\\(?:[nrtbfv]|["'])/;

const PAYLOAD_ESCAPES: Record<string, string> = {
	n: '\n',
	r: '\r',
	t: '\t',
	b: '\u0008',
	f: '\u000C',
	v: '\u000B',
	'"': '"',
	"'": "'",
	'\\': '\\'
};

function decodePayloadEscapes(value: string): string {
	return value.replace(/\\(.)/g, (whole, char: string) => PAYLOAD_ESCAPES[char] ?? whole);
}

/** `null` when the body type has no grammar to check against. */
function isStructuredBodyValid(bodyType: BodyType, text: string): boolean | null {
	if (!text.trim()) return null;
	if (bodyType === 'json') {
		try {
			JSON.parse(text);
			return true;
		} catch {
			return false;
		}
	}
	if (bodyType === 'xml') {
		if (typeof DOMParser === 'undefined') return null;
		const doc = new DOMParser().parseFromString(text, 'application/xml');
		return doc.getElementsByTagName('parsererror').length === 0;
	}
	return null;
}

/**
 * Turns shell-level escape sequences of an imported body back into characters. It
 * runs only when the raw text cannot be what the user meant: a body that already
 * parses as JSON/XML is kept verbatim, and a body with real line breaks is kept too,
 * because there `\n` is content rather than an encoded break. Form-encode bodies are
 * left alone: their rows go into a table that cannot hold control characters.
 */
function unescapeImportedBody(raw: string, bodyType: BodyType): string {
	if (!raw || bodyType === 'form' || !ESCAPED_PAYLOAD.test(raw)) return raw;
	const decoded = decodePayloadEscapes(raw);
	if (decoded === raw) return raw;
	if (isStructuredBodyValid(bodyType, raw) === true) return raw;
	if (isStructuredBodyValid(bodyType, decoded) === true) return decoded;
	return /[\r\n]/.test(raw) ? raw : decoded;
}

const CURL_FLAGS_WITH_VALUE = new Set([
	'-o',
	'--output',
	'-m',
	'--max-time',
	'--connect-timeout',
	'-x',
	'--proxy',
	'--cacert',
	'--cert',
	'--key',
	'--retry',
	'--retry-delay',
	'--resolve',
	'--interface',
	'--limit-rate'
]);

const CURL_FLAGS_IGNORED = new Set([
	'-L',
	'--location',
	'-k',
	'--insecure',
	'-s',
	'--silent',
	'-S',
	'--show-error',
	'-v',
	'--verbose',
	'-i',
	'--include',
	'-f',
	'--fail',
	'--compressed',
	'--http1.1',
	'--http2',
	'--http2-prior-knowledge',
	'-g',
	'--globoff'
]);

/**
 * curl's `-F` grammar puts trailing parameters after the value
 * (`name=@file.txt;filename=alias.txt;type=text/plain`). Only the trailing pair is
 * taken apart, so a semicolon inside the value itself survives.
 */
function splitFormParameters(raw: string): { value: string; filename: string } {
	// curl accepts `;filename=` and `;type=` in any order after the value, and each
	// parameter ends at the next semicolon. Other semicolons stay inside the text, so
	// a plain field value like `a;b` is not cut apart by this parser.
	const parameter = /;filename=([^;]*)|;type=([^;]*)/g;
	let value = '';
	let filename = '';
	let cursor = 0;
	for (const match of raw.matchAll(parameter)) {
		value += raw.slice(cursor, match.index ?? 0);
		cursor = (match.index ?? 0) + match[0].length;
		if (match[1] !== undefined) filename = match[1];
	}
	value += raw.slice(cursor);
	return { value, filename };
}

/**
 * cmd.exe escapes every special character with a caret, so Chrome's "Copy as cURL
 * (cmd)" wraps each argument in `^"…^"` and writes `^$`, `^|`, `^(`, `^ ` as well.
 * A caret before a double quote is the marker, and it is only looked for outside
 * POSIX single-quoted arguments, where a caret is literal text.
 */
function usesCmdCaretQuoting(command: string): boolean {
	let inSingleQuote = false;
	for (let index = 0; index < command.length; index += 1) {
		const char = command[index];
		if (inSingleQuote) {
			if (char === "'") inSingleQuote = false;
			continue;
		}
		if (char === "'") {
			inSingleQuote = true;
			continue;
		}
		if (char === '^' && command[index + 1] === '"') return true;
	}
	return false;
}

/** Boundary of a `multipart/form-data; boundary=…` value, without its quotes. */
function contentTypeBoundary(contentType: string): string {
	const value = /boundary=([^;]+)/i.exec(contentType)?.[1] ?? '';
	return value.trim().replace(/^"|"$/g, '');
}

/** `name="…"` or `name=…` of a part header line; `filename` cannot match `name`. */
function partAttribute(headerText: string, attribute: string): string {
	const quoted = new RegExp(`\\b${attribute}="([^"]*)"`, 'i').exec(headerText);
	if (quoted) return quoted[1];
	return new RegExp(`\\b${attribute}=([^;\\s]+)`, 'i').exec(headerText)?.[1] ?? '';
}

interface MultipartBodyParts {
	fields: RestProperty[];
	files: RestFileRow[];
}

// A dumped break, together with the indentation a continuation line carries with it:
// cmd.exe escapes a break as `^` + break and the joiner of a multi-line command adds
// two spaces, so one payload break can reach the parser as two breaks and start the
// next line with spaces. `LEADING_FRAMING` eats that run at the start of a chunk,
// `BLANK_LINE` finds the header separator through it, and `TRAILING_FRAMING` removes it
// before the next delimiter — a leftover `\r` inside a value is exactly what
// `validateMultipartValue` reports.
const LEADING_FRAMING = /^(?:[\r\n][ \t]*)+/;
const BLANK_LINE = /[\r\n][ \t]*[\r\n]/;
const TRAILING_FRAMING = /[ \t]*(?:[\r\n][ \t]*)+$/;

/**
 * Splits a `multipart/form-data` payload that an exporter put into `--data-raw` back
 * into parts. `boundaryHint` may be empty: then the boundary is read from the first
 * delimiter line. A body with no delimiter, or with no `Content-Disposition` part, is
 * not a multipart dump and answers `null` so the caller keeps it as text.
 *
 * A part with `filename` cannot carry its bytes through a command line, so it becomes
 * a file row without a path: `validateFileRows` then reports `file-missing` instead of
 * sending an empty part.
 */
function parseMultipartBody(boundaryHint: string, body: string): MultipartBodyParts | null {
	if (!body.trim()) return null;
	const boundary =
		contentTypeBoundary(boundaryHint) || (/^--([^\r\n]+)/.exec(body)?.[1] ?? '');
	if (!boundary || !body.includes(`--${boundary}`)) return null;

	const fields: RestProperty[] = [];
	const files: RestFileRow[] = [];
	// Everything before the first delimiter is a preamble, and the chunk after the
	// closing `--boundary--` starts with the remaining `--`.
	for (const chunk of body.split(`--${boundary}`).slice(1)) {
		const text = chunk.replace(LEADING_FRAMING, '');
		if (!text || text.startsWith('--')) break;
		const headerEnd = text.search(BLANK_LINE);
		if (headerEnd < 0) continue;
		const headerText = text.slice(0, headerEnd);
		// Only the `Content-Disposition` line carries the part's names: the parameter
		// runs to the next `;` or to the end of that line, so `Content-Type` below it
		// must not be swallowed into the file name.
		const disposition = /content-disposition:[^\r\n]*/i.exec(headerText)?.[0] ?? '';
		if (!/form-data/i.test(disposition)) continue;
		const name = partAttribute(disposition, 'name');
		if (!name) continue;
		// The value is whatever sits between the blank line and the next delimiter; the
		// framing runs around it belong to the dump, not to the part.
		const value = text.slice(headerEnd).replace(LEADING_FRAMING, '').replace(TRAILING_FRAMING, '');
		const filename = filenameFromDisposition(disposition);
		if (filename) files.push({ name, path: '', filename });
		else fields.push({ name, value });
	}
	return fields.length || files.length ? { fields, files } : null;
}

/** Strips cmd.exe's caret escaping and the doubled `%` of a batch file. */
function unescapeCmdText(text: string): string {
	return text
		.replace(/\^([\s\S])/g, (_, char: string) => char)
		.replace(/%%/g, '%');
}

/**
 * Chrome's "Copy as cURL (cmd)" writes a multipart payload *after* an empty
 * `--data-raw "^"`: the dump continues on the following lines, each closed by the `^`
 * that joins the next line and indented like the arguments. Tokenizing cannot carry it
 * — a delimiter line starts with `-`, so it reads as an unknown flag — so the dump is
 * rebuilt from the raw text instead: de-escape the cmd carets first, then drop the
 * indent and the joiner's trailing blanks from every line. Only a placeholder argument
 * (`""`) opens that region, so a command whose body really fits in one argument never
 * loses it.
 */
function cmdWrappedPayload(command: string): string | null {
	const flag = /(?:^|\s)(?:--data(?:-raw|-binary|-ascii)?|-d)[ \t]+(\S+)/g;
	let tail = '';
	let match: RegExpExecArray | null;
	while ((match = flag.exec(command))) {
		// `""`, `"^"` and `^"^"` all mean "the payload follows on its own lines".
		if (match[1].replace(/[\^"']/g, '')) continue;
		tail = command.slice(match.index + match[0].length);
	}
	if (!tail.trim()) return null;
	const lines = unescapeCmdText(tail)
		.split(/\r\n|\r|\n/)
		.map((line) => line.replace(/^[ \t]+/, '').replace(/[ \t]+$/, ''));
	while (lines.length && lines[0] === '') lines.shift();
	while (lines.length && lines[lines.length - 1] === '') lines.pop();
	return lines.length > 1 ? lines.join('\r\n') : null;
}

export function parseCurl(command: string): ParsedCurl | null {
	// A caret-quoted command keeps its own line breaks: inside a quoted argument cmd
	// escapes a break as `^` + break, and dropping the caret alone preserves the body.
	// Every other flavor folds a line continuation into a space instead.
	const caretQuoted = usesCmdCaretQuoting(command);
	let normalized = command.replace(/\\\r?\n/g, ' ');
	if (!caretQuoted) normalized = normalized.replace(/\^\r?\n/g, ' ');
	// Windows commands quote arguments either plainly (`"value"`) or with a caret
	// (`^"value^"`), and batch files double `%`. A caret before a quote covers the
	// browser's cmd.exe flavor, whose arguments are fully caret-escaped; a plain
	// `curl.exe` command only loses its quoting carets, so literal carets in values
	// survive. POSIX commands never enter either branch.
	const firstWord = normalized.trimStart().split(/\s+/)[0] ?? '';
	if (caretQuoted) {
		normalized = unescapeCmdText(normalized);
	} else if (firstWord.toLowerCase().endsWith('curl.exe')) {
		normalized = normalized.replace(/\^"/g, '"').replace(/%%/g, '%');
	}
	const tokens = tokenizeCurl(normalized);
	if (tokens.length === 0) return null;

	const executable = tokens[0].replace(/^.*[/\\]/, '').toLowerCase();
	if (executable !== 'curl' && executable !== 'curl.exe') return null;

	let method = '';
	let url = '';
	const headers: RestProperty[] = [];
	const bodyParts: string[] = [];
	const multipart: RestProperty[] = [];
	const files: RestFileRow[] = [];

	const addHeader = (value: string) => {
		const header = splitHeader(value);
		if (!header) return;
		const existing = headers.findIndex(
			(item) => item.name.toLowerCase() === header.name.toLowerCase()
		);
		if (existing >= 0) headers[existing] = header;
		else headers.push(header);
	};

	// `-F name=@file` uploads a file; `--form-string` keeps `@` as literal text.
	const addFormPart = (raw: string, interpretFile: boolean) => {
		const separator = raw.indexOf('=');
		if (separator < 0) return;
		const name = raw.slice(0, separator);
		if (!name) return;
		const { value, filename } = splitFormParameters(raw.slice(separator + 1));
		if (interpretFile && value.startsWith('@') && value.length > 1) {
			const path = value.slice(1);
			files.push({ name, path, filename: filename || basenameOf(path) });
		} else {
			multipart.push({ name, value });
		}
	};

	for (let index = 1; index < tokens.length; index += 1) {
		const token = tokens[index];

		if (token === '-X' || token === '--request') {
			method = tokens[index + 1] ?? method;
			index += 1;
			continue;
		}
		if (token === '-H' || token === '--header') {
			addHeader(tokens[index + 1] ?? '');
			index += 1;
			continue;
		}
		if (token === '-F' || token === '--form') {
			addFormPart(tokens[index + 1] ?? '', true);
			index += 1;
			continue;
		}
		if (token === '--form-string') {
			addFormPart(tokens[index + 1] ?? '', false);
			index += 1;
			continue;
		}
		if (
			token === '-d' ||
			token === '--data' ||
			token === '--data-raw' ||
			token === '--data-binary' ||
			token === '--data-ascii'
		) {
			bodyParts.push(tokens[index + 1] ?? '');
			index += 1;
			continue;
		}
		if (token === '--data-urlencode') {
			const value = tokens[index + 1] ?? '';
			const separator = value.indexOf('=');
			if (separator > 0) {
				const name = value.slice(0, separator);
				const raw = value.slice(separator + 1);
				bodyParts.push(`${encodeURIComponent(name)}=${encodeURIComponent(raw)}`);
			} else {
				bodyParts.push(encodeURIComponent(value));
			}
			index += 1;
			continue;
		}
		if (token === '--url') {
			url = tokens[index + 1] ?? url;
			index += 1;
			continue;
		}
		if (token === '-b' || token === '--cookie') {
			const value = tokens[index + 1] ?? '';
			if (value.includes('=')) addHeader(`Cookie: ${value}`);
			index += 1;
			continue;
		}
		if (token === '-A' || token === '--user-agent') {
			addHeader(`User-Agent: ${tokens[index + 1] ?? ''}`);
			index += 1;
			continue;
		}
		if (token === '-e' || token === '--referer') {
			addHeader(`Referer: ${tokens[index + 1] ?? ''}`);
			index += 1;
			continue;
		}
		if (token === '-u' || token === '--user') {
			const credentials = tokens[index + 1] ?? '';
			if (credentials) {
				try {
					addHeader(`Authorization: Basic ${btoa(credentials)}`);
				} catch {
					/* ignore credentials that cannot be encoded */
				}
			}
			index += 1;
			continue;
		}
		if (CURL_FLAGS_WITH_VALUE.has(token)) {
			index += 1;
			continue;
		}
		if (CURL_FLAGS_IGNORED.has(token)) continue;
		if (token.startsWith('-')) continue;
		if (!url) url = token;
	}

	if (!url.trim()) return null;

	const rawBody = bodyParts.join('&');
	// A browser export puts the whole multipart body into `--data-raw`, so the payload
	// itself is the source of the `Form` tables, not only `-F` flags.
	let embedded = rawBody ? parseMultipartBody(getHeader(headers, 'content-type'), rawBody) : null;
	if (!embedded && caretQuoted) {
		const wrapped = cmdWrappedPayload(command);
		if (wrapped) embedded = parseMultipartBody(getHeader(headers, 'content-type'), wrapped);
	}
	if (embedded) {
		multipart.push(...embedded.fields);
		files.push(...embedded.files);
	}
	const hasFormParts = multipart.length > 0 || files.length > 0;
	// curl sends `-d` together with `-F` as extra parts of the same multipart body.
	if (hasFormParts && rawBody && !embedded) multipart.push(...parseForm(rawBody));
	const contentTypeIndex = headers.findIndex((header) => header.name.toLowerCase() === 'content-type');
	// The client generates the boundary, so an imported boundary from another tool is
	// noise the user cannot act on; dropping it keeps the header list honest.
	if (hasFormParts && contentTypeIndex >= 0) headers.splice(contentTypeIndex, 1);

	const contentType = getHeader(headers, 'content-type');
	const importedType = hasFormParts ? 'multipart' : bodyTypeFromContentType(contentType) ?? sniffBodyType(rawBody);
	const textBody = unescapeImportedBody(rawBody, importedType);
	// Re-sniff after de-escaping: an escaped payload usually only looks like JSON or
	// XML once the escapes are gone, and there is no Content-Type to trust.
	const bodyType = hasFormParts
		? 'multipart'
		: bodyTypeFromContentType(contentType) ?? sniffBodyType(textBody);
	const form = bodyType === 'form' ? parseForm(rawBody) : [];
	// Form-encode rows and Form tables live in their own storage, so an imported body
	// of those kinds does not occupy the JSON/XML/Text buffer.
	const body = bodyType === 'form' || bodyType === 'multipart' ? '' : textBody;

	return {
		method: (method || (rawBody || hasFormParts ? 'POST' : 'GET')).toUpperCase(),
		url,
		headers,
		body,
		bodyType,
		form,
		multipart,
		files
	};
}
