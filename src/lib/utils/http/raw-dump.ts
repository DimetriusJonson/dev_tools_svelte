import { encodeForm } from "./query";
import { defaultContentType } from "./content-type";
import { buildMultipartPreview } from "./multipart";
import { normalizeUrl } from "./query";
import { DEFAULT_USER_AGENT } from "./types";
import type { BodyType, MultipartPreviewOptions, RestBodySource, RestProperty } from "./types";
export function resolveRequestBody(source: RestBodySource): string {
	if (source.body_type === 'form') return encodeForm(source.form);
	if (source.body_type === 'multipart') return '';
	return source.body;
}
export function buildRawRequestPreview(
	method: string,
	url: string,
	headers: RestProperty[],
	body: string,
	bodyType: BodyType,
	options?: MultipartPreviewOptions
): string {
	const parsed = normalizeUrl(url);
	if (!parsed) return `${method.toUpperCase()} ${url}`;
	const multipart = bodyType === 'multipart' ? options : undefined;
	// A multipart boundary belongs inside the content-type, so a hand-typed
	// Content-Type header is replaced the same way the encoders replace it.
	const prepared = headers
		.filter((header) => header.name.trim())
		.filter((header) => !(multipart && header.name.toLowerCase() === 'content-type'))
		.map((header) => ({ ...header }));
	const has = (name: string) =>
		prepared.some((header) => header.name.toLowerCase() === name.toLowerCase());

	if (!has('user-agent')) prepared.push({ name: 'user-agent', value: DEFAULT_USER_AGENT });
	if (!has('accept-encoding')) prepared.push({ name: 'accept-encoding', value: 'gzip' });
	if (!has('host')) {
		const port = parsed.port ? `:${parsed.port}` : '';
		prepared.push({ name: 'host', value: `${parsed.hostname}${port}` });
	}

	const previewBody = multipart ? buildMultipartPreview(multipart) : body;
	if (multipart || previewBody) {
		if (!has('content-type')) {
			const value = multipart
				? defaultContentType('multipart', multipart.boundary)
				: defaultContentType(bodyType);
			prepared.push({ name: 'content-type', value });
		}
		if (!has('content-length')) {
			prepared.push({ name: 'content-length', value: String(byteLength(previewBody)) });
		}
	}

	const path = `${parsed.pathname || '/'}${parsed.search}`;
	const lines = [`${method.toUpperCase()} ${path} HTTP/1.1`];
	for (const header of prepared) lines.push(`${header.name}: ${header.value}`);
	return `${lines.join('\r\n')}\r\n\r\n${previewBody}`;
}

/**
 * Builds the raw HTTP response dump: the status line the server answered with, one
 * header per line, the blank line that separates the headers from the payload, and the
 * body exactly as it arrived — never formatted, never re-encoded.
 *
 * A stored answer from a database written before the status line was persisted has no
 * first line; that dump still shows what was kept, so an empty status line is skipped
 * rather than invented. With neither line nor body there is nothing to show, hence `''`.
 */
export function buildRawResponse(
	statusLine: string,
	headers: RestProperty[],
	body: string
): string {
	const lines: string[] = [];
	if (statusLine.trim()) lines.push(statusLine.trim());
	for (const header of headers) {
		if (header.name.trim()) lines.push(`${header.name}: ${header.value}`);
	}
	if (!lines.length) return body;
	return `${lines.join('\r\n')}\r\n\r\n${body}`;
}

export function formatRestSize(bytes: number): string {
	if (bytes < 1024) return `${bytes} bytes`;
	if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(2)} KiB`;
	return `${(bytes / (1024 * 1024)).toFixed(2)} MiB`;
}

export function formatRestTime(milliseconds: number): string {
	if (milliseconds < 1000) return `${Math.round(milliseconds)} ms`;
	return `${(milliseconds / 1000).toFixed(2)} sec`;
}

export function byteLength(value: string): number {
	return new TextEncoder().encode(value).length;
}
