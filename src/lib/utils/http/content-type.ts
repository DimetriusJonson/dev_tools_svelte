import { getHeader } from "./headers";
import type { BodyType, RestProperty } from "./types";
export function bodyTypeFromContentType(contentType: string): BodyType | null {
	const value = contentType.toLowerCase();
	if (value.includes('multipart/form-data')) return 'multipart';
	if (value.includes('json')) return 'json';
	if (value.includes('xml')) return 'xml';
	if (value.includes('x-www-form-urlencoded')) return 'form';
	if (value.startsWith('text/') || value.length > 0) return 'text';
	return null;
}

export function detectLanguageFromContentType(contentType: string): 'json' | 'xml' | 'html' | 'text' | null {
	const value = contentType.toLowerCase();
	if (!value) return null;
	// Anything whose subtype says HTML is read by the HTML language: `text/html`,
	// `application/xhtml+xml`, `application/xhtml`, `text/x-html`, `application/…+html`.
	// This runs before the XML test so XHTML never falls through to the XML language.
	if (value.includes('html')) return 'html';
	if (value.includes('json')) return 'json';
	if (value.includes('xml')) return 'xml';
	if (
		value.startsWith('text/') ||
		value.includes('javascript') ||
		value.includes('ecmascript') ||
		value.includes('x-www-form-urlencoded') ||
		value.includes('yaml') ||
		value.includes('csv') ||
		value.includes('svg')
	) {
		return 'text';
	}
	return null;
}

export function detectLanguageFromHeaders(
	headers: RestProperty[],
	body: string
): 'json' | 'xml' | 'html' | 'text' | null {
	const fromType = detectLanguageFromContentType(getHeader(headers, 'content-type'));
	if (fromType) return fromType;
	const trimmed = body.trimStart();
	if (!trimmed) return null;
	if (trimmed.startsWith('<')) {
		// An HTML tag or an HTML doctype is HTML even without a `text/html` header;
		// other markup is better read by the XML language.
		const lower = trimmed.toLowerCase();
		return lower.includes('<html') || lower.startsWith('<!doctype html') ? 'html' : 'xml';
	}
	if (trimmed.startsWith('{') || trimmed.startsWith('[')) return 'json';
	return 'text';
}
export const MULTIPART_BOUNDARY_PLACEHOLDER = 'BoundaryPlaceholder';
export function defaultContentType(bodyType: BodyType, boundary?: string): string {
	switch (bodyType) {
		case 'json':
			return 'application/json';
		case 'xml':
			return 'application/xml';
		case 'form':
			return 'application/x-www-form-urlencoded';
		case 'multipart':
			return `multipart/form-data; boundary=${boundary ?? MULTIPART_BOUNDARY_PLACEHOLDER}`;
		default:
			return 'text/plain';
	}
}

/**
 * A boundary is a random UUID so it cannot collide with the text of a field value.
 * The desktop encoder generates its own in Rust; this one is used for the browser
 * request and for the raw-request preview, where it is only display text.
 */
export function multipartBoundary(): string {
	const crypto = globalThis.crypto as Crypto | undefined;
	if (crypto && typeof crypto.randomUUID === 'function') return crypto.randomUUID();
	const bytes = new Uint8Array(16);
	if (crypto && typeof crypto.getRandomValues === 'function') crypto.getRandomValues(bytes);
	else for (let index = 0; index < bytes.length; index += 1) bytes[index] = Math.floor(Math.random() * 256);
	bytes[6] = (bytes[6] & 0x0f) | 0x40;
	bytes[8] = (bytes[8] & 0x3f) | 0x80;
	const hex = Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('');
	return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

/**
 * Media types for the browser build, where there is no OS media-type table. The
 * desktop encoder resolves the same thing through `mime_guess`, which knows more
 * extensions; both fall back to `application/octet-stream`.
 */
const MEDIA_TYPES: Record<string, string> = {
	txt: 'text/plain',
	md: 'text/markdown',
	csv: 'text/csv',
	html: 'text/html',
	htm: 'text/html',
	xml: 'application/xml',
	json: 'application/json',
	yaml: 'application/x-yaml',
	yml: 'application/x-yaml',
	toml: 'application/toml',
	js: 'text/javascript',
	mjs: 'text/javascript',
	css: 'text/css',
	svg: 'image/svg+xml',
	png: 'image/png',
	jpg: 'image/jpeg',
	jpeg: 'image/jpeg',
	gif: 'image/gif',
	webp: 'image/webp',
	pdf: 'application/pdf',
	zip: 'application/zip',
	gz: 'application/gzip',
	tar: 'application/x-tar',
	mp3: 'audio/mpeg',
	wav: 'audio/wav',
	mp4: 'video/mp4',
	webm: 'video/webm',
	woff: 'font/woff',
	woff2: 'font/woff2',
	ttf: 'font/ttf',
	otf: 'font/otf',
	xlsx: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
	docx: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
	pptx: 'application/vnd.openxmlformats-officedocument.presentationml.presentation'
};

export function contentTypeForFilename(filename: string): string {
	const extension = filename.includes('.')
		? filename.slice(filename.lastIndexOf('.') + 1).toLowerCase()
		: '';
	return MEDIA_TYPES[extension] ?? 'application/octet-stream';
}

/** Last path segment of a POSIX or Windows path. */
export function basenameOf(path: string): string {
	const trimmed = path.replace(/[\\/]+$/, '');
	const index = Math.max(trimmed.lastIndexOf('/'), trimmed.lastIndexOf('\\'));
	return index < 0 ? trimmed : trimmed.slice(index + 1);
}
