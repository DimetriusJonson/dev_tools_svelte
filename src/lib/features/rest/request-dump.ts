import type { BodyType, RestRequest } from '$lib/services/rest';
import type { CurlShell, RestFileRow, RestProperty } from '$lib/utils/http/types';
import { buildCurl } from '$lib/utils/curl/build';
import { buildRawRequestPreview, resolveRequestBody } from '$lib/utils/http/raw-dump';
import { containsTemplate, substituteText, substituteUrl } from '$lib/utils/vars';
import type { VarValues } from '$lib/utils/vars';

/** A request with its `{{ name }}` templates already rewritten. */
export interface RenderedRequest {
	method: string;
	url: string;
	headers: RestProperty[];
	body: string;
	body_type: BodyType;
	form: RestProperty[];
	multipart: RestProperty[];
	files: RestFileRow[];
}

/**
 * The request with its templates rewritten from `values`. Only the places the
 * backend substitutes are touched: a template in the host, path, a query name, a
 * header name or a part name stays as typed, because such a request is refused
 * rather than sent.
 */
export function withValues(request: RestRequest, values: VarValues): RenderedRequest {
	const render = (text: string) => (containsTemplate(text) ? substituteText(text, values) : text);
	return {
		method: request.method,
		url: substituteUrl(request.url, values),
		headers: request.headers.map((row) => ({ name: row.name, value: render(row.value) })),
		body: render(request.body),
		body_type: request.body_type,
		form: request.form.map((row) => ({ name: row.name, value: render(row.value) })),
		multipart: request.multipart.map((row) => ({ name: row.name, value: render(row.value) })),
		files: request.files.map((row) => ({ ...row }))
	};
}

/** The read-only request dump of a rendered request, with the preview's boundary. */
export function dumpPreview(source: RenderedRequest, boundary: string): string {
	return buildRawRequestPreview(
		source.method,
		source.url,
		source.headers,
		resolveRequestBody(source),
		source.body_type,
		{ fields: source.multipart, files: source.files, boundary }
	);
}

/** The cURL text of an already rendered request. */
export function curlText(source: RenderedRequest, shell: CurlShell): string {
	return buildCurl(
		{
			method: source.method,
			url: source.url,
			headers: source.headers,
			body: resolveRequestBody(source),
			body_type: source.body_type,
			multipart: source.multipart,
			files: source.files
		},
		shell
	);
}
