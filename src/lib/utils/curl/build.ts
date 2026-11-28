import { basenameOf } from "../http/content-type";
import type { BodyType, CurlShell, RestFileRow, RestProperty } from "../http/types";
function quotePosix(value: string): string {
	return `'${value.replace(/'/g, `'\\''`)}'`;
}

/**
 * Quotes an argument for cmd.exe. Plain double quotes delimit the argument, and the
 * cmd.exe/CRT argv parser turns `\"` into a literal quote inside them; `^"value^"` is
 * deliberately not used because it does not enter cmd quoting mode, so `&` would split
 * the command. `%` stays single: interactive cmd.exe keeps it literal, which preserves
 * percent-encoded URLs (batch files need manual `%%`, see README). Newlines inside a
 * value would break the command, so they collapse to spaces.
 */
function quoteWindows(value: string): string {
	const inner = value
		.replace(/[\r\n]+/g, ' ')
		.replace(/\\/g, '\\\\')
		.replace(/"/g, '\\"');
	return `"${inner}"`;
}

export function buildCurl(
	request: {
		method: string;
		url: string;
		headers: RestProperty[];
		body: string;
		body_type?: BodyType;
		multipart?: RestProperty[];
		files?: RestFileRow[];
	},
	shell: CurlShell
): string {
	const quote = shell === 'posix' ? quotePosix : quoteWindows;
	const executable = shell === 'posix' ? 'curl' : 'curl.exe';
	// cmd.exe needs ` ^` before every newline so the lines are one command.
	const joiner = shell === 'posix' ? ' ' : ' ^\r\n';
	const methodPart = `--request ${request.method.toUpperCase()}`;
	const isMultipart = request.body_type === 'multipart';
	// curl sets its own boundary for `--form`, so a Content-Type from the table would
	// only contradict it.
	const headerParts = request.headers
		.filter((header) => header.name.trim())
		.filter((header) => !(isMultipart && header.name.toLowerCase() === 'content-type'))
		.map((header) => `-H ${quote(`${header.name}: ${header.value}`)}`);
	const bodyParts = isMultipart
		? multipartCurlParts(request.multipart ?? [], request.files ?? [], quote)
		: request.body
			? [`--data-raw ${quote(request.body)}`]
			: [];
	// cmd.exe is picky about the URL token position, so it goes right after curl.exe.
	const parts =
		shell === 'posix'
			? [executable, methodPart, ...headerParts, ...bodyParts, quote(request.url)]
			: [`${executable} ${quote(request.url)}`, methodPart, ...headerParts, ...bodyParts];
	return parts.join(joiner);
}

/**
 * `-F` parts for a multipart body. `--form-string` is not used because curl would
 * then refuse a `@` at the start of a value; a value with a leading `@` is rare and
 * the exported command is still readable. File rows without a path cannot be
 * exported, so they are skipped — `validateRequest` blocks that case beforehand.
 */
function multipartCurlParts(
	fields: RestProperty[],
	files: RestFileRow[],
	quote: (value: string) => string
): string[] {
	const parts: string[] = [];
	for (const field of fields) {
		if (!field.name.trim()) continue;
		parts.push(`--form ${quote(`${field.name.trim()}=${field.value}`)}`);
	}
	for (const file of files) {
		if (!file.name.trim() || !file.path.trim()) continue;
		const name = file.name.trim();
		const alias = file.filename.trim() && file.filename.trim() !== basenameOf(file.path.trim())
			? `;filename=${file.filename.trim()}`
			: '';
		parts.push(`--form ${quote(`${name}=@${file.path.trim()}${alias}`)}`);
	}
	return parts;
}
