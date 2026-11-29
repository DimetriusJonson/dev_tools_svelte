import { describe, expect, it } from 'vitest';
import { buildResponseView, type RestResponseView } from './RestResponseView';
import type { RestResponse } from '$lib/services/rest';

function restResponse(overrides: Partial<RestResponse> = {}): RestResponse {
	return {
		status: 200,
		status_text: 'OK',
		status_line: 'HTTP/1.1 200 OK',
		headers: [],
		body: 'answer',
		content_type: 'application/json',
		language: 'json',
		raw_request: '',
		duration_ms: 12,
		size: 6,
		is_attachment: false,
		is_binary: false,
		filename: null,
		...overrides
	};
}

describe('buildResponseView', () => {
	it('projects a finished answer with its status, size and time', () => {
		const view = buildResponseView({
			response: restResponse({ status: 204, duration_ms: 40, size: 9 }),
			savedBody: '',
			savedHeaders: [],
			savedStatusLine: '',
			text: 'answer'
		});
		expect(view.status).toBe(204);
		expect(view.time).toBe(40);
		expect(view.size).toBe(9);
		expect(view.language).toBe('json');
	});

	it('falls back to the stored body and headers when there is no live answer', () => {
		const view = buildResponseView({
			response: null,
			savedBody: 'stored',
			savedHeaders: [{ name: 'content-type', value: 'text/xml' }],
			savedStatusLine: 'HTTP/1.1 500 Internal Server Error',
			text: 'stored'
		});
		expect(view.text).toBe('stored');
		expect(view.raw.startsWith('HTTP/1.1 500')).toBe(true);
		expect(view.language).toBe('xml');
	});

	it('keeps the raw dump as the bytes arrived, never the formatted mirror', () => {
		const view = buildResponseView({
			response: restResponse({ body: '<root/>' }),
			savedBody: '',
			savedHeaders: [],
			savedStatusLine: 'HTTP/1.1 200 OK',
			text: 'formatted-mirror'
		});
		expect(view.raw).toContain('<root/>');
		expect(view.raw).not.toContain('formatted-mirror');
	});

	it('marks an attachment and hides the save checkbox', () => {
		const view = buildResponseView({
			response: restResponse({ is_attachment: true, filename: 'report.pdf' }),
			savedBody: '',
			savedHeaders: [],
			savedStatusLine: '',
			text: ''
		});
		expect(view.isAttachment).toBe(true);
		expect(view.attachmentName).toBe('report.pdf');
		expect(view.showSave).toBe(false);
	});

	it('skips an empty status line rather than inventing one', () => {
		const view = buildResponseView({
			response: restResponse({ status_line: '', body: 'body' }),
			savedBody: 'body',
			savedHeaders: [],
			savedStatusLine: '',
			text: 'body'
		});
		expect(view.raw).toBe('body');
	});

	it('detects a binary answer from a content type without a language', () => {
		const view = buildResponseView({
			response: restResponse({ content_type: 'application/octet-stream', language: null, body: '' }),
			savedBody: '',
			savedHeaders: [],
			savedStatusLine: '',
			text: ''
		});
		expect(view.isBinary).toBe(true);
		expect(view.showSave).toBe(false);
	});
});