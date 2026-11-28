import { getHeader } from "../http/headers";
import { parseCookies } from "../http/cookies";
import { querySegments } from "../http/query";
import type { PropertyKind, RequestValidationSource, RestFileRow, RestProperty, ValidationIssue, ValidationKind } from "../http/types";
// RFC 9110 §5.6.2 token. Header names and cookie names are both tokens.
const TOKEN_PATTERN = /^[A-Za-z0-9!#$%&'*+\-.^_`|~]+$/;
const TOKEN_CHARACTER = /[A-Za-z0-9!#$%&'*+\-.^_`|~]/;
// RFC 9110 field-value keeps OWS (SP and HTAB) and printable characters. CR, LF
// and the rest of the control range would let a value break out of the framing.
const CONTROL_CHARACTER = /[\u0000-\u0008\u000A-\u001F\u007F]/;
// RFC 3986 §3.4: query = *( pchar / "/" / "?" ), and pchar already covers
// unreserved characters, sub-delims, ":" and "@". Percent-escapes are checked apart.
const QUERY_CHARACTER = /[A-Za-z0-9\-._~!$&'()*+,;=:@/?]/;
const PERCENT_ESCAPE = /^[0-9A-Fa-f]{2}/;
// RFC 6265 §4.1.1 cookie-value: printable ASCII without DQUOTE, comma, semicolon
// or backslash, because those delimit or quote the Cookie header.
const COOKIE_VALUE_CHARACTER = /[\u0021\u0023-\u002B\u002D-\u003A\u003C-\u005B\u005D-\u007E]/;
// A `{{ name }}` template is rewritten by the desktop backend before the request goes on
// the wire, so the braces and the spaces of its spelling never reach the field grammar:
// a cookie value becomes part of the `Cookie` header and a query value is percent-encoded
// by `Url::parse`. The name rules match the scanner in `utils/vars.ts` and `vars.rs`, so
// `{{ a b }}` and `{{1}}` stay ordinary text and are still reported.
const TEMPLATE_SPAN = /\{\{\s*[A-Za-z_][A-Za-z0-9_]*\s*\}\}/g;

/** Hides every template behind one allowed character so only the text around it is judged. */
function withoutTemplates(text: string): string {
	return text.includes('{{') ? text.replace(TEMPLATE_SPAN, 'x') : text;
}

export function describeCharacter(character: string): string {
	switch (character) {
		case '\r':
			return '␍';
		case '\n':
			return '␊';
		case '\t':
			return '␉';
		case ' ':
			return '␠';
		default: {
			const code = character.codePointAt(0) ?? 0;
			if (code < 0x20 || code === 0x7f) {
				return `U+${code.toString(16).toUpperCase().padStart(4, '0')}`;
			}
			return character;
		}
	}
}

function firstDisallowed(text: string, allowed: RegExp): string {
	for (const character of text) {
		if (!allowed.test(character)) return character;
	}
	return '';
}

// A percent sign is legal only as the start of a complete `%XX` escape, so the
// scan skips the two hexadecimal digits with it instead of judging them apart.
function firstQueryViolation(text: string): string {
	for (let index = 0; index < text.length; index += 1) {
		const character = text[index];
		if (character === '%') {
			if (!PERCENT_ESCAPE.test(text.slice(index + 1))) return '%';
			index += 2;
			continue;
		}
		if (!QUERY_CHARACTER.test(character)) return character;
	}
	return '';
}

function makeIssue(
	kind: ValidationKind,
	field: 'name' | 'value',
	text: string,
	character: string
): ValidationIssue {
	return { kind, field, name: text, char: describeCharacter(character) };
}

export function validateHeaderName(name: string): ValidationIssue | null {
	if (!name) return null;
	if (!TOKEN_PATTERN.test(name)) {
		return makeIssue('header-name', 'name', name, firstDisallowed(name, TOKEN_CHARACTER));
	}
	return null;
}

export function validateHeaderValue(value: string): ValidationIssue | null {
	if (!value) return null;
	const match = CONTROL_CHARACTER.exec(value);
	if (match) return makeIssue('header-value', 'value', value, match[0]);
	return null;
}

export function validateCookieName(name: string): ValidationIssue | null {
	if (!name) return null;
	if (!TOKEN_PATTERN.test(name)) {
		return makeIssue('cookie-name', 'name', name, firstDisallowed(name, TOKEN_CHARACTER));
	}
	return null;
}

export function validateCookieValue(value: string): ValidationIssue | null {
	if (!value) return null;
	// The row is folded into the `Cookie` header, where the backend substitutes the
	// template, so only the text around a template has to be a cookie value.
	const character = firstDisallowed(withoutTemplates(value), COOKIE_VALUE_CHARACTER);
	if (character) return makeIssue('cookie-value', 'value', value, character);
	return null;
}

// Query rows are written into the URL verbatim, so they must already be valid. A template
// in a **value** is exempt: `Url::parse` percent-encodes its braces and spaces and the
// backend substitutes it before sending. A template in a parameter name is a place the
// backend refuses rather than substitutes, so its braces stay reported.
function validateQueryText(text: string, field: 'name' | 'value'): ValidationIssue | null {
	if (!text) return null;
	const character = firstQueryViolation(field === 'value' ? withoutTemplates(text) : text);
	if (character) return makeIssue('query-param', field, text, character);
	return null;
}

// Form rows are percent-encoded when the request is sent, so only characters that
// cannot survive the message framing are rejected here.
function validateFormText(text: string, field: 'name' | 'value'): ValidationIssue | null {
	if (!text) return null;
	const match = CONTROL_CHARACTER.exec(text);
	if (match) return makeIssue('form-param', field, text, match[0]);
	return null;
}

// A multipart part name is a `Content-Disposition` parameter written inside quotes and
// it is never percent-encoded, so it has to stay an RFC 9110 token. The value is
// written raw into the body, so only the framing characters are rejected.
function validateMultipartName(name: string): ValidationIssue | null {
	if (!name) return null;
	if (!TOKEN_PATTERN.test(name)) {
		return makeIssue('multipart-field-name', 'name', name, firstDisallowed(name, TOKEN_CHARACTER));
	}
	return null;
}

function validateMultipartValue(value: string): ValidationIssue | null {
	if (!value) return null;
	const match = CONTROL_CHARACTER.exec(value);
	if (match) return makeIssue('multipart-field-value', 'value', value, match[0]);
	return null;
}

/** Validates one cell of a property table. Blank cells are not errors. */
export function validatePropertyField(
	kind: PropertyKind,
	field: 'name' | 'value',
	text: string
): ValidationIssue | null {
	if (!text) return null;
	switch (kind) {
		case 'header':
			return field === 'name' ? validateHeaderName(text) : validateHeaderValue(text);
		case 'cookie':
			return field === 'name' ? validateCookieName(text) : validateCookieValue(text);
		case 'query':
			return validateQueryText(text, field);
		case 'form':
			return validateFormText(text, field);
		case 'multipart':
			return field === 'name' ? validateMultipartName(text) : validateMultipartValue(text);
	}
}

/**
 * A row needs a name to reach the request at all: header rows, cookie rows and
 * form rows with a blank name are dropped on persistence and on the wire, so the
 * value in such a row silently disappears. A fully empty row is harmless noise and
 * is not reported, while a value without a name is.
 */
export function validateRowName(row: RestProperty): ValidationIssue | null {
	if (row.name.trim() || !row.value.trim()) return null;
	return { kind: 'name-required', field: 'name', name: '', char: '' };
}

function validatePropertyRow(
	kind: PropertyKind,
	row: RestProperty,
	index: number
): ValidationIssue[] {
	const issues: ValidationIssue[] = [];
	const missingName = validateRowName(row);
	if (missingName) issues.push({ ...missingName, row: index });
	for (const field of ['name', 'value'] as const) {
		const issue = validatePropertyField(kind, field, row[field]);
		if (issue) issues.push({ ...issue, name: row.name.trim() || row[field], row: index });
	}
	return issues;
}

export function validateProperties(kind: PropertyKind, rows: RestProperty[]): ValidationIssue[] {
	return rows.flatMap((row, index) => validatePropertyRow(kind, row, index));
}

/**
 * Query rows are shown decoded, so the raw query string of the URL is what has to
 * follow RFC 3986. Issues carry the row index they belong to.
 */
export function validateQueryUrl(url: string): ValidationIssue[] {
	return querySegments(url)
		.map((segment, index): ValidationIssue | null => {
			const separator = segment.indexOf('=');
			const rawName = separator < 0 ? segment : segment.slice(0, separator);
			const rawValue = separator < 0 ? '' : segment.slice(separator + 1);
			// `?=1` is syntactically legal RFC 3986 but carries no name, so the
			// table row cannot be edited into anything sensible.
			if (!rawName && rawValue) {
				return { kind: 'name-required', field: 'name', name: '', char: '', row: index };
			}
			const issue = validateQueryText(rawName, 'name') ?? validateQueryText(rawValue, 'value');
			if (!issue) return null;
			return { ...issue, name: rawName || rawValue, row: index };
		})
		.filter((issue): issue is ValidationIssue => issue !== null);
}

/**
 * A file row must point at something the request can read: `path` on the desktop, the
 * picked `File` in the browser. A row that keeps only its filename after a reload has
 * no bytes left, so the send has to be blocked rather than silently dropping the part.
 */
export function validateFileRow(row: RestFileRow, index: number): ValidationIssue[] {
	const issues: ValidationIssue[] = [];
	const name = row.name.trim();
	// Something was picked, even if its content is gone: that is a row to report, not noise.
	const hasContent = Boolean(row.path.trim() || row.filename.trim() || row.file);
	const isReadable = Boolean(row.path.trim() || row.file);

	if (!name && hasContent) {
		issues.push({ kind: 'name-required', field: 'name', name: '', char: '', row: index });
	}
	if (name && !TOKEN_PATTERN.test(name)) {
		issues.push({
			...makeIssue('multipart-file-name', 'name', name, firstDisallowed(name, TOKEN_CHARACTER)),
			row: index
		});
	}
	if (name && !isReadable) {
		issues.push({ kind: 'file-missing', field: 'value', name, char: '', row: index });
	}
	return issues;
}

export function validateFileRows(rows: RestFileRow[]): ValidationIssue[] {
	return rows.flatMap((row, index) => validateFileRow(row, index));
}

/** Everything that goes on the wire: headers, cookies, query and the active body tables. */
export function validateRequest(request: RequestValidationSource): ValidationIssue[] {
	return [
		...validateProperties('header', request.headers),
		...validateProperties('cookie', parseCookies(request.headers)),
		...validateQueryUrl(request.url),
		// Body tables only reach the request when their tab is selected.
		...(request.body_type === 'form' ? validateProperties('form', request.form) : []),
		...(request.body_type === 'multipart'
			? [
					...validateProperties('multipart', request.multipart ?? []),
					...validateFileRows(request.files ?? [])
				]
			: [])
	];
}
