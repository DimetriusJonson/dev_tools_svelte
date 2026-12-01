import { pickSaveFile, sharedFileName } from '$lib/services/files';
import {
	cancelRestRequest,
	clearRestResponse,
	downloadRestResponse,
	executeRestRequest,
	saveRestResponse
} from '$lib/services/rest';
import type { RestRequest, RestResponse, ResponseTab } from '$lib/services/rest';
import { isTauriRuntime } from '$lib/services/db';
import { get } from 'svelte/store';
import { t } from '$lib/stores/i18n';
import { notify, notifyError } from '$lib/stores/toast';
import { copyText } from '$lib/utils/clipboard';
import { formatContent } from '$lib/utils/formatters';
import { describeVarError } from '$lib/utils/vars';
import { buildResponseView } from './RestResponseView';
import { validationFailure } from './request-validation';

/** What the response panel needs from the selected request and its autosave. */
interface ResponseSource {
	active: () => RestRequest | null;
	activeId: () => string | null;
	patchActive: (patch: Partial<RestRequest>) => void;
	syncRow: (id: string, patch: Partial<RestRequest>) => void;
	flushSave: (target: RestRequest) => Promise<void>;
	setResponseTab: (tab: ResponseTab) => void;
	/** A request with `{{ name }}` templates only the desktop app can send. */
	needsDesktop: () => boolean;
}

/**
 * The response panel: the answer of the running call, its editable mirror, the
 * preview switch and the save/download/copy actions of the received bytes.
 */
export function createResponseStore(source: ResponseSource) {
	let response = $state<RestResponse | null>(null);
	// The bytes to show: a stored body re-read after a restart is shown as it was saved.
	let responseText = $state('');
	let previewEnabled = $state(false);
	let running = $state(false);
	let aborting = $state(false);
	let downloading = $state(false);

	const responseView = $derived(
		buildResponseView({
			response,
			savedBody: source.active()?.response_body ?? '',
			savedHeaders: source.active()?.response_headers ?? [],
			savedStatusLine: source.active()?.response_status_line ?? '',
			text: responseText
		})
	);

	/** A body the Save checkbox can store: not an attachment, not binary, and readable. */
	function isSavableResponse(result: RestResponse): boolean {
		return !result.is_attachment && !result.is_binary && result.language !== null;
	}

	/** Opens another request: its stored answer is shown unformatted, a new call is not made. */
	function openFor(request: RestRequest): void {
		response = null;
		responseText = request.response_body ?? '';
		previewEnabled = false;
	}

	function clear(): void {
		response = null;
		responseText = '';
	}

	function transform(kind: 'format' | 'unescape'): void {
		if (responseView.language !== 'json' && responseView.language !== 'xml') return;
		try {
			responseText = formatContent(responseView.language, responseText, {
				indent: 4,
				doFormat: kind === 'format',
				doUnescape: kind === 'unescape'
			});
		} catch {
			notify(get(t)('formatter.invalid'), 'error');
		}
	}

	async function copyResponse(): Promise<void> {
		if (responseText) await copyText(responseText);
	}

	async function copyRawResponse(): Promise<void> {
		if (responseView.raw) await copyText(responseView.raw);
	}

	async function run(): Promise<void> {
		if (running) {
			aborting = true;
			try {
				await cancelRestRequest();
			} catch (error) {
				aborting = false;
				notifyError(error, get(t)('common.error'));
			}
			return;
		}
		const target = source.active();
		if (!target) return;
		if (!target.url.trim()) {
			notify(get(t)('rest.urlRequired'), 'error');
			return;
		}
		// Rows that break RFC 9110/3986 never reach the network; they stay highlighted.
		const failure = validationFailure(target);
		if (failure) {
			notify(failure, 'error');
			return;
		}
		// Substitution needs the value behind the template, and only the desktop app
		// can read it.
		if (source.needsDesktop()) {
			notify(get(t)('vars.desktopOnlySend'), 'error');
			return;
		}

		void source.flushSave(target);
		running = true;
		aborting = false;
		previewEnabled = false;

		try {
			const result = await executeRestRequest({
				method: target.method,
				url: target.url,
				headers: target.headers,
				body: target.body,
				body_type: target.body_type,
				// Form-encode rows win over the text body when that tab is active, and
				// the Form tables replace it entirely when the Form tab is active.
				form: target.form,
				multipart: target.multipart,
				files: target.files
			});
			if (source.activeId() === target.id) {
				response = result;
				responseText = result.body;
				source.setResponseTab('response');
			}
			if (target.save_response && isSavableResponse(result)) {
				await persistResponse(target, result);
			}
		} catch (error) {
			if (aborting || String(error).toLowerCase().includes('aborted')) {
				notify(get(t)('rest.aborted'), 'info');
			} else {
				// A substitution failure arrives as a code (`unknown-var:`, `secret-store:`),
				// so it is localized here rather than shown as backend text.
				notifyError(describeVarError(error, get(t)), get(t)('rest.requestFailed'));
			}
		} finally {
			running = false;
			aborting = false;
		}
	}

	async function persistResponse(target: RestRequest, result: RestResponse): Promise<void> {
		const patch = {
			response_body: result.body,
			response_headers: result.headers,
			raw_request: result.raw_request,
			response_status_line: result.status_line
		};
		try {
			await saveRestResponse(
				target.id,
				result.body,
				result.headers,
				result.raw_request,
				result.status_line
			);
			source.syncRow(target.id, patch);
		} catch (error) {
			notifyError(error, get(t)('common.error'));
		}
	}

	async function toggleSaveResponse(checked: boolean): Promise<void> {
		const target = source.active();
		if (!target) return;
		source.patchActive({ save_response: checked });
		if (checked) {
			if (response && isSavableResponse(response)) {
				await persistResponse(target, response);
			}
			return;
		}

		try {
			await clearRestResponse(target.id);
			source.syncRow(target.id, {
				response_body: null,
				response_headers: [],
				raw_request: null,
				response_status_line: null
			});
			// The Raw tab reads the stored dump, so it goes with the stored body.
			if (!response) responseText = '';
		} catch (error) {
			notifyError(error, get(t)('common.error'));
		}
	}

	async function download(): Promise<void> {
		const target = source.active();
		if (!target) return;
		const failure = validationFailure(target);
		if (failure) {
			notify(failure, 'error');
			return;
		}
		if (source.needsDesktop()) {
			notify(get(t)('vars.desktopOnlySend'), 'error');
			return;
		}
		// The name can come from the server's `content-disposition`, so it is reduced
		// to a base name before it reaches the save dialog or the browser download.
		const name = sharedFileName(responseView.attachmentName || 'response.bin');
		const input = {
			method: target.method,
			url: target.url,
			headers: target.headers,
			body: target.body,
			body_type: target.body_type,
			form: target.form,
			multipart: target.multipart,
			files: target.files
		};
		try {
			if (isTauriRuntime()) {
				const path = await pickSaveFile(name);
				if (!path) return;
				downloading = true;
				await downloadRestResponse(input, path, name);
			} else {
				downloading = true;
				await downloadRestResponse(input, '', name);
			}
			notify(get(t)('rest.downloaded', { name }), 'success');
		} catch (error) {
			notifyError(describeVarError(error, get(t)), get(t)('rest.downloadFailed'));
		} finally {
			downloading = false;
		}
	}

	return {
		get response() {
			return response;
		},
		get responseText() {
			return responseText;
		},
		get previewEnabled() {
			return previewEnabled;
		},
		set previewEnabled(value: boolean) {
			previewEnabled = value;
		},
		get running() {
			return running;
		},
		get aborting() {
			return aborting;
		},
		get downloading() {
			return downloading;
		},
		get responseView() {
			return responseView;
		},
		openFor,
		clear,
		run,
		download,
		transform,
		copyResponse,
		copyRawResponse,
		toggleSaveResponse
	};
}
