import type { RestProperty } from "./types";
export function splitFragment(url: string): { withoutFragment: string; fragment: string } {
	const index = url.indexOf('#');
	if (index < 0) return { withoutFragment: url, fragment: '' };
	return { withoutFragment: url.slice(0, index), fragment: url.slice(index) };
}

export function querySegments(url: string): string[] {
	const { withoutFragment } = splitFragment(url);
	const index = withoutFragment.indexOf('?');
	if (index < 0) return [];
	const query = withoutFragment.slice(index + 1);
	if (!query) return [];
	return query.split('&').filter((segment) => segment.length > 0);
}

export function parseQuery(url: string): RestProperty[] {
	return querySegments(url).map((segment) => {
		const separator = segment.indexOf('=');
		const rawName = separator < 0 ? segment : segment.slice(0, separator);
		const rawValue = separator < 0 ? '' : segment.slice(separator + 1);
		return { name: decodeQueryPart(rawName), value: decodeQueryPart(rawValue) };
	});
}

/**
 * The decoding `form_decode` applies: `+` is a space and a complete `%XX` escape becomes
 * its character, so a template typed into the Query table — which `buildQuery` writes as
 * `%7B%7B%20name%20%7D%7D` — arrives in the form the scanner reads. A broken escape keeps
 * the text as it stands.
 */
export function decodeQueryPart(value: string): string {
	try {
		return decodeURIComponent(value.replace(/\+/g, ' '));
	} catch {
		return value;
	}
}

export function buildQuery(rows: RestProperty[]): string {
	return rows
		// A row with no name and no value is noise and goes away; a value with no
		// name is kept as `=value` so editing the name does not delete the value.
		// `validateQueryUrl` reports it, and the request stays blocked until it is fixed.
		.filter((row) => row.name.trim().length > 0 || row.value.trim().length > 0)
		.map(
			(row) =>
				`${encodeURIComponent(row.name)}=${encodeURIComponent(row.value)}`
		)
		.join('&');
}

export function updateUrlQuery(url: string, rows: RestProperty[]): string {
	const { withoutFragment, fragment } = splitFragment(url);
	const index = withoutFragment.indexOf('?');
	const base = index < 0 ? withoutFragment : withoutFragment.slice(0, index);
	const query = buildQuery(rows);
	return `${base}${query ? `?${query}` : ''}${fragment}`;
}
export function encodeForm(rows: RestProperty[]): string {
	const params = new URLSearchParams();
	for (const row of rows) {
		if (row.name.trim()) params.append(row.name, row.value);
	}
	return params.toString();
}

export function parseForm(body: string): RestProperty[] {
	if (!body.trim()) return [];
	const params = new URLSearchParams(body);
	return Array.from(params.entries()).map(([name, value]) => ({ name, value }));
}
export function normalizeUrl(raw: string): URL | null {
	const trimmed = raw.trim();
	if (!trimmed) return null;
	try {
		return new URL(trimmed.includes('://') ? trimmed : `http://${trimmed}`);
	} catch {
		return null;
	}
}
