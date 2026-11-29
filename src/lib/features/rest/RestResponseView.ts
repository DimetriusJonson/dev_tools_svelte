import { detectLanguageFromHeaders } from '$lib/utils/http/content-type';
import { filenameFromDisposition, getHeader, isAttachmentDisposition } from '$lib/utils/http/headers';
import { buildRawResponse, byteLength } from '$lib/utils/http/raw-dump';
import type { RestResponse } from '$lib/services/rest';
import type { RestProperty } from '$lib/utils/http/types';

/** The state the response panel renders from. Pure projection of a finished answer. */
export interface RestResponseView {
	status: number | null;
	size: number;
	time: number | null;
	headers: RestProperty[];
	text: string;
	language: 'json' | 'xml' | 'html' | 'text' | null;
	raw: string;
	attachmentName: string;
	isAttachment: boolean;
	isBinary: boolean;
	hasText: boolean;
	canFormat: boolean;
	canPreview: boolean;
	showSave: boolean;
}

/** Build the view the `Rest<｜DSML｜parameter name="Response"｜｜DSML｜parameter> panel reads.
 *
 * `text` is the editable mirror (`responseText` on the page); `raw` keeps the bytes as they
 * arrived, never the formatted mirror, so the `Raw` tab stays comparable with what the server
 * actually sent — including for a response read back from SQLite.
 */
export function buildResponseView(input: {
	response: RestResponse | null;
	savedBody: string;
	savedHeaders: RestProperty[];
	savedStatusLine: string;
	text: string;
}): RestResponseView {
	const headers: RestProperty[] = input.response?.headers ?? input.savedHeaders;
	const bodyText: string = input.response?.body ?? input.savedBody ?? '';
	const contentType: string = input.response?.content_type ?? getHeader(headers, 'content-type');
	const language = input.response?.language ?? detectLanguageFromHeaders(headers, bodyText);
	const attachmentHeader = getHeader(headers, 'content-disposition');
	const attachmentName: string =
		input.response?.filename ?? filenameFromDisposition(attachmentHeader) ?? '';
	const isAttachment =
		Boolean(input.response?.is_attachment) || isAttachmentDisposition(attachmentHeader);
	// An attachment is never binary; without an answer and a content type a body is
	// neither binary nor an attachment, so the editor shows it instead of the card.
	const isBinary =
		Boolean(input.response?.is_binary) ||
		(!language && contentType.length > 0 && !isAttachment);
	const text = input.text;
	const hasText = text.length > 0;
	const canFormat = language === 'json' || language === 'xml';
	const canPreview = language === 'html' && hasText;
	const statusLine: string = input.response?.status_line ?? input.savedStatusLine ?? '';
	return {
		status: input.response?.status ?? null,
		size: input.response ? input.response.size : bodyText ? byteLength(bodyText) : 0,
		time: input.response?.duration_ms ?? null,
		headers,
		text,
		language,
		raw: buildRawResponse(statusLine, headers, bodyText),
		attachmentName,
		isAttachment,
		isBinary,
		hasText,
		canFormat,
		canPreview,
		showSave: !isAttachment && !isBinary
	};
}
