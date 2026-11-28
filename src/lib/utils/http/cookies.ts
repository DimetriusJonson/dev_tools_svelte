import type { RestProperty } from "./types";
import { getHeader } from "./headers";
export function parseCookies(headers: RestProperty[]): RestProperty[] {
	const value = getHeader(headers, 'cookie');
	if (!value.trim()) return [];
	return value
		.split(';')
		.map((segment) => segment.trim())
		.filter(Boolean)
		.map((segment) => {
			const separator = segment.indexOf('=');
			if (separator < 0) return { name: segment, value: '' };
			return {
				name: segment.slice(0, separator).trim(),
				value: segment.slice(separator + 1).trim()
			};
		});
}

export function buildCookieHeader(rows: RestProperty[]): string {
	return rows
		// A cookie with no name and no value is noise; a value with no name is kept
		// as `=value` so clearing the name does not delete the value, and
		// `validateProperties('cookie', …)` reports it as a missing name.
		.filter((row) => row.name.trim().length > 0 || row.value.trim().length > 0)
		.map((row) => `${row.name.trim()}=${row.value}`)
		.join('; ');
}

export function setCookieRows(headers: RestProperty[], rows: RestProperty[]): RestProperty[] {
	const value = buildCookieHeader(rows);
	const index = headers.findIndex((header) => header.name.trim().toLowerCase() === 'cookie');
	if (!value) {
		return headers.filter((_, itemIndex) => itemIndex !== index);
	}
	const next = [...headers];
	if (index >= 0) {
		next[index] = { name: 'Cookie', value };
	} else {
		next.push({ name: 'Cookie', value });
	}
	return next;
}
