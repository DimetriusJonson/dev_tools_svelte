import { updateRestRequest } from '$lib/services/rest';
import type {
	BodyType,
	MultipartTab,
	RequestTab,
	ResponseTab,
	RestRequest
} from '$lib/services/rest';
import { get } from 'svelte/store';
import { t } from '$lib/stores/i18n';
import { notifyError } from '$lib/stores/toast';
import { setCookieRows } from '$lib/utils/http/cookies';
import { updateUrlQuery } from '$lib/utils/http/query';
import type { RestFileRow, RestProperty } from '$lib/utils/http/types';

/** How long a burst of keystrokes waits before the request row is written. */
const SAVE_DEBOUNCE_MS = 450;

/** The response panel belongs to the request being opened, so it is told to follow. */
interface RequestStoreHooks {
	onSelect: (request: RestRequest) => void;
}

/**
 * The request list, the selected request and its autosave. Everything the request
 * panel edits goes through `patchActive`, so the panel components stay controlled and
 * one debounce owns every write of one request.
 */
export function createRequestStore(hooks: RequestStoreHooks) {
	let requests = $state<RestRequest[]>([]);
	let hydrated = $state(false);
	let activeId = $state<string | null>(null);
	let active = $state<RestRequest | null>(null);
	let requestTab = $state<RequestTab>('headers');
	let multipartTab = $state<MultipartTab>('fields');
	let responseTab = $state<ResponseTab>('response');
	let saveTimer: ReturnType<typeof setTimeout> | undefined;

	function cloneRequest(request: RestRequest): RestRequest {
		return {
			...request,
			headers: request.headers.map((header) => ({ ...header })),
			form: request.form.map((row) => ({ ...row })),
			multipart: request.multipart.map((row) => ({ ...row })),
			// The picked `File` object is runtime state: a clone must keep it, or the
			// browser build could not send the part it just picked.
			files: request.files.map((row) => ({ ...row })),
			response_headers: request.response_headers.map((header) => ({ ...header }))
		};
	}

	function toUpdate(request: RestRequest) {
		return {
			id: request.id,
			project_id: request.project_id,
			name: request.name,
			method: request.method,
			url: request.url,
			body: request.body,
			body_type: request.body_type,
			save_response: request.save_response,
			headers: request.headers,
			form: request.form,
			multipart: request.multipart,
			// Storage keeps the path and the display name only; the in-memory `File`
			// belongs to this session and would serialize as an empty object.
			files: request.files.map(({ name, path, filename }) => ({ name, path, filename })),
			request_tab: requestTab,
			multipart_tab: multipartTab,
			response_tab: responseTab
		};
	}

	async function flushSave(target: RestRequest | null = active): Promise<void> {
		if (saveTimer) {
			clearTimeout(saveTimer);
			saveTimer = undefined;
		}
		if (!target) return;
		try {
			await updateRestRequest(toUpdate(target));
		} catch (error) {
			notifyError(error, get(t)('common.error'));
		}
	}

	function scheduleSave(): void {
		if (!hydrated || !active) return;
		if (saveTimer) clearTimeout(saveTimer);
		saveTimer = setTimeout(() => {
			saveTimer = undefined;
			void flushSave();
		}, SAVE_DEBOUNCE_MS);
	}

	/** Writes a field of the selected request into the list row and arms the autosave. */
	function patchActive(patch: Partial<RestRequest>): void {
		if (!active) return;
		const next = { ...active, ...patch };
		active = next;
		// Each body tab owns its table, so the merged list row always takes the current
		// tables and buffer from `next` rather than a patch that mentions only some.
		requests = requests.map((request) =>
			request.id === next.id
				? {
						...request,
						...patch,
						body: next.body,
						headers: next.headers,
						form: next.form,
						multipart: next.multipart,
						files: next.files
					}
				: request
		);
		scheduleSave();
	}

	/** Writes a field that the backend has already stored, so no autosave is armed. */
	function syncRow(id: string, patch: Partial<RestRequest>): void {
		requests = requests.map((request) => (request.id === id ? { ...request, ...patch } : request));
		if (active?.id === id) active = { ...active, ...patch };
	}

	function selectRequest(id: string): void {
		if (active && active.id !== id) void flushSave(active);
		const found = requests.find((request) => request.id === id);
		if (!found) return;
		activeId = id;
		active = cloneRequest(found);
		// The tabs this request was left on are restored instead of resetting, so a
		// request reopens exactly as it was closed.
		requestTab = found.request_tab;
		multipartTab = found.multipart_tab;
		responseTab = found.response_tab;
		hooks.onSelect(found);
	}

	function clearActive(): void {
		activeId = null;
		active = null;
	}

	// Open tabs are part of the request record: each switch patches the row, and the
	// shared debounce writes it, so the request reopens on the same panels.
	function setRequestTab(tab: RequestTab): void {
		if (!active || active.request_tab === tab) return;
		requestTab = tab;
		patchActive({ request_tab: tab });
	}

	function setMultipartTab(tab: MultipartTab): void {
		if (!active || active.multipart_tab === tab) return;
		multipartTab = tab;
		patchActive({ multipart_tab: tab });
	}

	function setResponseTab(tab: ResponseTab): void {
		if (!active || active.response_tab === tab) return;
		responseTab = tab;
		patchActive({ response_tab: tab });
	}

	function setBodyType(type: BodyType): void {
		if (!active || active.body_type === type) return;
		// The Form-encode table has its own storage, so switching tabs never copies
		// rows into the JSON/XML/Text buffer or parses that buffer into rows.
		patchActive({ body_type: type });
	}

	function applyHeaders(rows: RestProperty[]): void {
		patchActive({ headers: rows });
	}

	function applyQuery(rows: RestProperty[]): void {
		if (!active) return;
		patchActive({ url: updateUrlQuery(active.url, rows) });
	}

	function applyCookies(rows: RestProperty[]): void {
		if (!active) return;
		patchActive({ headers: setCookieRows(active.headers, rows) });
	}

	function applyBody(value: string): void {
		patchActive({ body: value });
	}

	function applyForm(rows: RestProperty[]): void {
		patchActive({ form: rows });
	}

	function applyMultipartFields(rows: RestProperty[]): void {
		patchActive({ multipart: rows });
	}

	function applyMultipartFiles(rows: RestFileRow[]): void {
		patchActive({ files: rows });
	}

	function setRequests(next: RestRequest[]): void {
		requests = next;
	}

	function updateRequests(transform: (list: RestRequest[]) => RestRequest[]): void {
		requests = transform(requests);
	}

	function addRequest(row: RestRequest): void {
		requests = [...requests, row];
	}

	function syncActive(patch: Partial<RestRequest>): void {
		if (active) active = { ...active, ...patch };
	}

	function cancelSave(): void {
		if (!saveTimer) return;
		clearTimeout(saveTimer);
		saveTimer = undefined;
	}

	return {
		get requests() {
			return requests;
		},
		get hydrated() {
			return hydrated;
		},
		set hydrated(value: boolean) {
			hydrated = value;
		},
		get activeId() {
			return activeId;
		},
		get active() {
			return active;
		},
		get requestTab() {
			return requestTab;
		},
		get multipartTab() {
			return multipartTab;
		},
		get responseTab() {
			return responseTab;
		},
		setRequests,
		updateRequests,
		addRequest,
		syncRow,
		syncActive,
		patchActive,
		selectRequest,
		clearActive,
		flushSave,
		cancelSave,
		setBodyType,
		setRequestTab,
		setMultipartTab,
		setResponseTab,
		applyHeaders,
		applyQuery,
		applyCookies,
		applyBody,
		applyForm,
		applyMultipartFields,
		applyMultipartFiles
	};

}
