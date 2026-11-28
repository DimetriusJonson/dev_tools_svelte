export const DEFAULT_USER_AGENT = 'WebDevUsefulTools Client';

export interface RestProperty {
	name: string;
	value: string;
}

export type BodyType = 'json' | 'xml' | 'text' | 'form' | 'multipart';
export type CurlShell = 'posix' | 'windows';

/** Tabs of the request panel, the `Form` sub-tables and the response panel. */
export type RequestTab = 'headers' | 'query' | 'cookies' | 'raw';
export type MultipartTab = 'fields' | 'files';
export type ResponseTab = 'response' | 'headers' | 'raw';

export const REQUEST_TABS: RequestTab[] = ['headers', 'query', 'cookies', 'raw'];
export const MULTIPART_TABS: MultipartTab[] = ['fields', 'files'];
export const RESPONSE_TABS: ResponseTab[] = ['response', 'headers', 'raw'];

/**
 * A tab code read back from storage. Only the codes the panel really renders survive;
 * anything else (a record written before the tabs were stored, a hand-edited row) falls
 * back to the first tab, mirroring the Rust normalizers in `rest.rs`.
 */
function normalizeTab<T extends string>(value: unknown, tabs: T[], fallback: T): T {
	const code = typeof value === 'string' ? value.trim().toLowerCase() : '';
	return tabs.includes(code as T) ? (code as T) : fallback;
}

export function normalizeRequestTab(value: unknown): RequestTab {
	return normalizeTab(value, REQUEST_TABS, 'headers');
}

export function normalizeMultipartTab(value: unknown): MultipartTab {
	return normalizeTab(value, MULTIPART_TABS, 'fields');
}

export function normalizeResponseTab(value: unknown): ResponseTab {
	return normalizeTab(value, RESPONSE_TABS, 'response');
}

/**
 * A `multipart/form-data` file part. `path` is what the desktop dialog picked and
 * what goes to SQLite; `file` only exists in the browser build, where the bytes come
 * from an `<input type=file>` and live in memory for the session.
 */
export interface RestFileRow {
	name: string;
	path: string;
	filename: string;
	file?: File | null;
}

export interface ParsedCurl {
	method: string;
	url: string;
	headers: RestProperty[];
	body: string;
	bodyType: BodyType;
	form: RestProperty[];
	multipart: RestProperty[];
	files: RestFileRow[];
}
export interface RestBodySource {
	body: string;
	body_type: BodyType;
	form: RestProperty[];
	multipart?: RestProperty[];
	files?: RestFileRow[];
}
export interface MultipartPreviewOptions {
	fields: RestProperty[];
	files: RestFileRow[];
	boundary: string;
}
/** Which property table a value belongs to; each one has its own grammar. */
export type PropertyKind = 'header' | 'cookie' | 'query' | 'form' | 'multipart';

export type ValidationKind =
	| 'header-name'
	| 'header-value'
	| 'cookie-name'
	| 'cookie-value'
	| 'query-param'
	| 'form-param'
	| 'multipart-field-name'
	| 'multipart-field-value'
	| 'multipart-file-name'
	| 'file-missing'
	| 'name-required';

export interface ValidationIssue {
	kind: ValidationKind;
	field: 'name' | 'value';
	/** Property name for display; it falls back to the offending text. */
	name: string;
	/** The offending character in a displayable form, such as `␍` or `U+0000`. */
	char: string;
	/** Row index within the table or the query string; absent for a single cell. */
	row?: number;
}
export interface RequestValidationSource {
	url: string;
	headers: RestProperty[];
	form: RestProperty[];
	body_type: BodyType;
	multipart?: RestProperty[];
	files?: RestFileRow[];
}
