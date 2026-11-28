import { basenameOf, contentTypeForFilename } from "./content-type";
import type { MultipartPreviewOptions, RestFileRow, RestProperty } from "./types";
function quoteParameter(value: string): string {
	return value.replace(/["\\]/g, '_').replace(/[\r\n]/g, ' ');
}

/** True when the filename needs RFC 5987 `filename*` to survive. */
function needsExtendedFilename(filename: string): boolean {
	return !/^[A-Za-z0-9 .!#$%&'*+\-.^_`|~@()\[\]{}]+$/.test(filename);
}
export function buildMultipartPreview(options: MultipartPreviewOptions): string {
	const { boundary } = options;
	const lines: string[] = [];
	for (const field of options.fields) {
		if (!field.name.trim()) continue;
		lines.push(
			`--${boundary}`,
			`content-disposition: form-data; name="${quoteParameter(field.name.trim())}"`,
			'',
			field.value
		);
	}
	for (const file of options.files) {
		if (!file.name.trim()) continue;
		const filename = file.filename || (file.path ? basenameOf(file.path) : '');
		const parameters = [
			`name="${quoteParameter(file.name.trim())}"`,
			`filename="${quoteParameter(filename)}"`
		];
		if (needsExtendedFilename(filename)) parameters.push(`filename*=UTF-8''${encodeURIComponent(filename)}`);
		lines.push(
			`--${boundary}`,
			`content-disposition: form-data; ${parameters.join('; ')}`,
			`content-type: ${contentTypeForFilename(file.path || filename)}`,
			'',
			file.path ? `<bytes of ${file.path}>` : `<bytes of ${filename}, not loaded>`
		);
	}
	lines.push(`--${boundary}--`);
	return `${lines.join('\r\n')}\r\n`;
}

/**
 * Browser execution path: the bytes come from the picked `File` object, which only
 * lives in memory for the current session. `null` means a file row lost its object
 * after a reload, and `validateRequest` already blocks such a request.
 */
export function buildMultipartFormData(fields: RestProperty[], files: RestFileRow[]): FormData | null {
	const form = new FormData();
	for (const field of fields) {
		if (!field.name.trim()) continue;
		form.append(field.name.trim(), field.value);
	}
	for (const file of files) {
		if (!file.name.trim()) continue;
		if (!file.file) return null;
		form.append(file.name.trim(), file.file, file.filename || file.file.name);
	}
	return form;
}
