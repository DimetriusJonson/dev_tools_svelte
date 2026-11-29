<script lang="ts">
	import { onMount } from 'svelte';
	import Icon from '$lib/components/Icon.svelte';
	import RestExplorer from '$lib/features/rest/components/RestExplorer.svelte';
	import RestReqParamsUrl from '$lib/features/rest/components/RestReqParamsUrl.svelte';
	import RestReqParamsCommon from '$lib/features/rest/components/RestReqParamsCommon.svelte';
	import RestReqParamsBody from '$lib/features/rest/components/RestReqParamsBody.svelte';
	import RestResponsePanel from '$lib/features/rest/components/RestResponse.svelte';
	import { t } from '$lib/stores/i18n';
	import { notify, notifyError } from '$lib/stores/toast';
	import { copyText, readClipboardText } from '$lib/utils/clipboard';
	import { formatContent } from '$lib/utils/formatters';
	import { pickSaveFile, sharedFileName } from '$lib/services/files';
	import { isTauriRuntime } from '$lib/services/db';
	import {
		REST_EXPLORER_LAYOUT_KEY,
		loadLayout,
		restRequestKey,
		saveLayout
	} from '$lib/services/layout';
	import {
		clearRestResponse,
		createRestProject,
		createRestRequest,
		deleteRestProject,
		deleteRestRequest,
		duplicateRestRequest,
		executeRestRequest,
		cancelRestRequest,
		downloadRestResponse,
		listRestProjects,
		listRestRequests,
		loadRestSelection,
		renameRestProject,
		renameRestRequest,
		resolveRestSelection,
		saveRestResponse,
		saveRestSelection,
		updateRestRequest,
		type BodyType,
		type MultipartTab,
		type RequestTab,
		type RestProject,
		type RestRequest,
		type RestResponse,
		type ResponseTab
	} from '$lib/services/rest';
	import {
		buildCurl
	} from '$lib/utils/curl/build';
	import {
		parseCurl,
	} from '$lib/utils/curl/parse';
	import {
		multipartBoundary,
	} from '$lib/utils/http/content-type';
	import {
		setCookieRows
	} from '$lib/utils/http/cookies';
	import {
		updateUrlQuery
	} from '$lib/utils/http/query';
	import {
		buildRawRequestPreview,
		resolveRequestBody
	} from '$lib/utils/http/raw-dump';
	import { blockedMessage } from '$lib/utils/validation';
	import { validateRequest } from '$lib/utils/validation/rules';
	import {
		containsTemplate,
		describeVarError,
		maskedValues,
		plainValues,
		referencedVarNames,
		requestHasTemplates,
		substituteText,
		substituteUrl,
		varValues,
		type VarValues
	} from '$lib/utils/vars';
	import { listGlobalVars, revealGlobalVar } from '$lib/services/vars';
	import { buildResponseView, type RestResponseView } from './RestResponseView';
	import type { CurlShell, RequestValidationSource, RestFileRow, RestProperty } from '$lib/utils/http/types';

	// Raw request preview needs a boundary that does not change on every keystroke.
	// The request itself always gets a fresh one from the encoder, so this marker is
	// only the layout hint shown before a run.
	const previewBoundary = multipartBoundary();

	// The variables this page can substitute into a dump or a cURL command. Plain
	// values come from the list; a safe value is read only when the user chose
	// "Replace", so nothing secret is fetched for the Raw tab.
	let vars = $state<VarValues>({});
	let secureDialog = $state(false);
	// The export waiting for the answer, so the dialog's buttons know what to copy.
	let pendingExport: { request: RestRequest; shell: CurlShell } | null = null;

	let projects = $state<RestProject[]>([]);
	let requests = $state<RestRequest[]>([]);
	let activeProjectId = $state<string | null>(null);
	let activeId = $state<string | null>(null);
	let active = $state<RestRequest | null>(null);
	let hydrated = $state(false);
	let loading = $state(true);
	let running = $state(false);
	let aborting = $state(false);
	let requestTab = $state<RequestTab>('headers');
	let multipartTab = $state<MultipartTab>('fields');
	let responseTab = $state<ResponseTab>('response');
	let response = $state<RestResponse | null>(null);
	let responseText = $state('');
	let previewEnabled = $state(false);
	let downloading = $state(false);
	let explorerWidth = $state(280);
	let requestWidth = $state(600);
	let topHeight = $state(340);
	let resizingExplorer = $state(false);
	let resizingSplit = $state(false);
	let resizingHeight = $state(false);
	let saveTimer: ReturnType<typeof setTimeout> | undefined;

	interface RenderedRequest {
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
	function withValues(request: RestRequest, values: VarValues): RenderedRequest {
		const render = (text: string) =>
			containsTemplate(text) ? substituteText(text, values) : text;
		return {
			method: request.method,
			url: substituteUrl(request.url, values),
			headers: request.headers.map((row) => ({ name: row.name, value: render(row.value) })),
			body: render(request.body),
			body_type: request.body_type,
			form: request.form.map((row) => ({ name: row.name, value: render(row.value) })),
			multipart: request.multipart.map((row) => ({
				name: row.name,
				value: render(row.value)
			})),
			files: request.files.map((row) => ({ ...row }))
		};
	}

	/** What the Raw tab shows before a run: plain values, safe ones as the mask. */
	const dumpSource = $derived(active ? withValues(active, maskedValues(vars)) : null);

	const filteredRequests = $derived(
		activeProjectId
			? requests.filter((request) => request.project_id === activeProjectId)
			: requests
	);

	const rawRequestText = $derived(
		response?.raw_request ??
			active?.raw_request ??
			(dumpSource
				? buildRawRequestPreview(
						dumpSource.method,
						dumpSource.url,
						dumpSource.headers,
						resolveRequestBody(dumpSource),
						dumpSource.body_type,
						{
							fields: dumpSource.multipart,
							files: dumpSource.files,
							boundary: previewBoundary
						}
					)
				: '')
	);

	// `{{ name }}` is expanded by the desktop backend, which is the only place that can
	// read the stored values. The browser build can only send the template verbatim.
	const templateNames = $derived(active ? referencedVarNames(active) : []);
	const hasTemplates = $derived(templateNames.length > 0);
	const templatesNeedDesktop = $derived(hasTemplates && !isTauriRuntime());

	/** The response panel's view, projected from the finished answer. */
	const responseView = $derived(
		buildResponseView({
			response,
			savedBody: active?.response_body ?? '',
			savedHeaders: active?.response_headers ?? [],
			savedStatusLine: active?.response_status_line ?? '',
			text: responseText
		})
	);

	/** Message that explains why a request cannot be sent, or `null` when it is valid. */
	function validationFailure(request: RequestValidationSource): string | null {
		return blockedMessage(validateRequest(request), $t);
	}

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

	function selectRequest(id: string): void {
		if (active && active.id !== id) void flushSave(active);
		const found = requests.find((request) => request.id === id);
		if (!found) return;
		activeId = id;
		active = cloneRequest(found);
		response = null;
		responseText = found.response_body ?? '';
		previewEnabled = false;
		// The tabs this request was left on are restored instead of resetting, so a
		// request reopens exactly as it was closed.
		requestTab = found.request_tab;
		multipartTab = found.multipart_tab;
		responseTab = found.response_tab;
		// Its panes too: a request that was left with a tall response panel reopens that way.
		void loadLayout(restRequestKey(id)).then((stored) => {
			if (activeId !== id) return;
			if (stored.width !== null) requestWidth = clampRequestWidth(stored.width);
			if (stored.height !== null) topHeight = clampTopHeight(stored.height);
		});
	}

	function selectProject(id: string | null): void {
		activeProjectId = id;
		if (id && active && active.project_id !== id) {
			void flushSave(active);
			activeId = null;
			active = null;
			response = null;
			responseText = '';
		}
	}

	// Non-reactive: it records what is already persisted so the effect below does not
	// rewrite the same selection after the initial restore.
	let savedSelection = '';

	function selectionKey(projectId: string | null, requestId: string | null): string {
		return `${projectId ?? ''}|${requestId ?? ''}`;
	}

	// The explorer selection outlives the session: it goes to SQLite (and to
	// localStorage in the browser build) so the app reopens on the same project and request.
	$effect(() => {
		if (!hydrated) return;
		const key = selectionKey(activeProjectId, activeId);
		if (key === savedSelection) return;
		savedSelection = key;
		void saveRestSelection({ project_id: activeProjectId, request_id: activeId });
	});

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
			notifyError(error, $t('common.error'));
		}
	}

	function scheduleSave(): void {
		if (!hydrated || !active) return;
		if (saveTimer) clearTimeout(saveTimer);
		saveTimer = setTimeout(() => {
			saveTimer = undefined;
			void flushSave();
		}, 450);
	}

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

	function setBodyType(type: BodyType): void {
		if (!active || active.body_type === type) return;
		// The Form-encode table has its own storage, so switching tabs never copies
		// rows into the JSON/XML/Text buffer or parses that buffer into rows.
		patchActive({ body_type: type });
	}

	// Open tabs are part of the request record: each switch patches the row, and the
	// shared 450 ms debounce writes it, so the request reopens on the same panels.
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

	function onHeadersChange(rows: RestProperty[]): void {
		patchActive({ headers: rows });
	}

	function onQueryChange(rows: RestProperty[]): void {
		if (!active) return;
		patchActive({ url: updateUrlQuery(active.url, rows) });
	}

	function onCookiesChange(rows: RestProperty[]): void {
		if (!active) return;
		patchActive({ headers: setCookieRows(active.headers, rows) });
	}

	function onFormChange(rows: RestProperty[]): void {
		patchActive({ form: rows });
	}

	function onMultipartFieldChange(rows: RestProperty[]): void {
		patchActive({ multipart: rows });
	}

	function onMultipartFileChange(rows: RestFileRow[]): void {
		patchActive({ files: rows });
	}

	function transformResponse(kind: 'format' | 'unescape'): void {
		if (responseView.language !== 'json' && responseView.language !== 'xml') return;
		try {
			responseText = formatContent(responseView.language, responseText, {
				indent: 4,
				doFormat: kind === 'format',
				doUnescape: kind === 'unescape'
			});
		} catch {
			notify($t('formatter.invalid'), 'error');
		}
	}

	async function copyResponse(): Promise<void> {
		if (responseText) await copyText(responseText);
	}

	async function copyRawResponse(): Promise<void> {
		if (responseView.raw) await copyText(responseView.raw);
	}

	async function runRequest(): Promise<void> {
		if (running) {
			aborting = true;
			try {
				await cancelRestRequest();
			} catch (error) {
				aborting = false;
				notifyError(error, $t('common.error'));
			}
			return;
		}
		if (!active) return;
		if (!active.url.trim()) {
			notify($t('rest.urlRequired'), 'error');
			return;
		}
		// Rows that break RFC 9110/3986 never reach the network; they stay highlighted.
		const failure = validationFailure(active);
		if (failure) {
			notify(failure, 'error');
			return;
		}
		// Substitution needs the value behind the template, and only the desktop app
		// can read it.
		if (templatesNeedDesktop) {
			notify($t('vars.desktopOnlySend'), 'error');
			return;
		}

		const target = active;
		void flushSave(target);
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
			if (activeId === target.id) {
				response = result;
				responseText = result.body;
				setResponseTab('response');
			}
			if (target.save_response && isSavableResponse(result)) {
				await persistResponse(target, result);
			}
		} catch (error) {
			if (aborting || String(error).toLowerCase().includes('aborted')) {
				notify($t('rest.aborted'), 'info');
			} else {
				// A substitution failure arrives as a code (`unknown-var:`, `secret-store:`),
				// so it is localized here rather than shown as backend text.
				notifyError(describeVarError(error, $t), $t('rest.requestFailed'));
			}
		} finally {
			running = false;
			aborting = false;
		}
	}

	function isSavableResponse(result: RestResponse): boolean {
		return !result.is_attachment && !result.is_binary && result.language !== null;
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
			requests = requests.map((request) =>
				request.id === target.id ? { ...request, ...patch } : request
			);
			if (active?.id === target.id) active = { ...active, ...patch };
		} catch (error) {
			notifyError(error, $t('common.error'));
		}
	}

	async function toggleSaveResponse(checked: boolean): Promise<void> {
		if (!active) return;
		const target = active;
		patchActive({ save_response: checked });
		if (checked) {
			if (response && isSavableResponse(response)) {
				await persistResponse(target, response);
			}
			return;
		}

		try {
			await clearRestResponse(target.id);
			const cleared = {
				response_body: null,
				response_headers: [],
				raw_request: null,
				response_status_line: null
			};
			requests = requests.map((request) =>
				request.id === target.id ? { ...request, ...cleared } : request
			);
			if (active?.id === target.id) active = { ...active, ...cleared };
			if (!response) responseText = '';
		} catch (error) {
			notifyError(error, $t('common.error'));
		}
	}

	async function createRequest(): Promise<void> {
		if (active) void flushSave(active);
		try {
			const created = await createRestRequest({
				project_id: activeProjectId,
				name: '',
				method: 'GET',
				url: '',
				body: '',
				body_type: 'json',
				save_response: false,
				headers: [],
				form: [],
				multipart: [],
				files: []
			});
			requests = [...requests, created];
			selectRequest(created.id);
		} catch (error) {
			notifyError(error, $t('common.error'));
		}
	}

	async function importCurl(): Promise<void> {
		let text = '';
		try {
			text = await readClipboardText();
		} catch (error) {
			notifyError(error, $t('rest.clipboardUnavailable'));
			return;
		}
		if (!text.trim()) {
			notify($t('rest.clipboardEmpty'), 'error');
			return;
		}
		const parsed = parseCurl(text);
		if (!parsed) {
			notify($t('rest.importInvalid'), 'error');
			return;
		}

		try {
			const created = await createRestRequest({
				project_id: activeProjectId,
				name: '',
				method: parsed.method,
				url: parsed.url,
				body: parsed.body,
				body_type: parsed.bodyType,
				save_response: false,
				headers: parsed.headers,
				form: parsed.form,
				multipart: parsed.multipart,
				files: parsed.files
			});
			requests = [...requests, created];
			selectRequest(created.id);
			notify($t('rest.imported'), 'success');
		} catch (error) {
			notifyError(error, $t('common.error'));
		}
	}

	async function createProject(name: string): Promise<void> {
		try {
			const project = await createRestProject(name);
			projects = [...projects, project];
			activeProjectId = project.id;
		} catch (error) {
			notifyError(error, $t('common.error'));
		}
	}

	async function renameProject(id: string, name: string): Promise<void> {
		try {
			await renameRestProject(id, name);
			projects = projects.map((project) =>
				project.id === id ? { ...project, name } : project
			);
		} catch (error) {
			notifyError(error, $t('common.error'));
		}
	}

	async function deleteProject(id: string): Promise<void> {
		try {
			await deleteRestProject(id);
			projects = projects.filter((project) => project.id !== id);
			requests = requests.map((request) =>
				request.project_id === id ? { ...request, project_id: null } : request
			);
			if (active?.project_id === id) {
				active = { ...active, project_id: null };
			}
			if (activeProjectId === id) activeProjectId = null;
			notify($t('rest.projectDeleted'), 'info');
		} catch (error) {
			notifyError(error, $t('common.error'));
		}
	}

	async function renameRequest(id: string, name: string): Promise<void> {
		try {
			await renameRestRequest(id, name);
			requests = requests.map((request) =>
				request.id === id ? { ...request, name } : request
			);
			if (active?.id === id) active = { ...active, name };
		} catch (error) {
			notifyError(error, $t('common.error'));
		}
	}

	async function duplicateRequest(id: string): Promise<void> {
		try {
			const copy = await duplicateRestRequest(id);
			requests = [...requests, copy];
			selectRequest(copy.id);
		} catch (error) {
			notifyError(error, $t('common.error'));
		}
	}

	async function deleteRequest(id: string): Promise<void> {
		// The pending autosave must land before the row goes away: `update_rest_request`
		// refuses an unknown id, so a racing save would surface as a failed update.
		if (active?.id === id) await flushSave(active);
		try {
			await deleteRestRequest(id);
			const remaining = requests.filter((request) => request.id !== id);
			requests = remaining;
			if (activeId === id) {
				activeId = null;
				active = null;
				response = null;
				responseText = '';
				if (remaining.length > 0) selectRequest(remaining[0].id);
			}
		} catch (error) {
			notifyError(error, $t('common.error'));
		}
	}

	async function executeRequestById(id: string): Promise<void> {
		selectRequest(id);
		await runRequest();
	}

	/** Reloads the variable list so a dump or an export never works from stale values. */
	async function refreshVars(): Promise<void> {
		if (!isTauriRuntime()) return;
		try {
			vars = varValues(await listGlobalVars());
		} catch (error) {
			notify(describeVarError(error, $t) || $t('vars.loadFailed'), 'error');
		}
	}

	/** The cURL text of a request with its templates rewritten from `values`. */
	function curlCommand(request: RestRequest, values: VarValues, shell: CurlShell): string {
		const source = withValues(request, values);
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

	/**
	 * Reads the values behind the safe templates of a request. They live in this page's
	 * memory for the duration of one copy and never reach SQLite or localStorage.
	 */
	async function revealSecureValues(request: RestRequest): Promise<VarValues> {
		const values: VarValues = { ...vars };
		for (const name of referencedVarNames(request)) {
			const entry = values[name];
			if (!entry?.secure) continue;
			const secret = await revealGlobalVar(entry.id);
			values[name] = { ...entry, value: secret };
		}
		return values;
	}

	/**
	 * Exports a request as cURL. Plain variables are always substituted; when the
	 * request also references a safe variable the user decides whether its real value
	 * goes into the clipboard or the template stays as text.
	 */
	async function exportCurl(request: RestRequest, shell: CurlShell): Promise<void> {
		if (!isTauriRuntime()) {
			// The browser build cannot read the variable store at all, so it would write
			// the template literally.
			if (requestHasTemplates(request)) {
				notify($t('vars.curlUnavailable'), 'error');
				return;
			}
			await copyText(curlCommand(request, vars, shell));
			return;
		}
		await refreshVars();
		if (!referencedVarNames(request).some((name) => vars[name]?.secure)) {
			await copyText(curlCommand(request, vars, shell));
			return;
		}
		pendingExport = { request, shell };
		secureDialog = true;
	}

	/** Answers the safe-variable question: "Replace" copies the real values. */
	async function resolveSecureExport(replace: boolean): Promise<void> {
		const target = pendingExport;
		pendingExport = null;
		secureDialog = false;
		if (!target) return;
		try {
			const values = replace ? await revealSecureValues(target.request) : plainValues(vars);
			await copyText(curlCommand(target.request, values, target.shell));
		} catch (error) {
			notify(describeVarError(error, $t) || $t('vars.loadFailed'), 'error');
		}
	}

	async function copyCurl(id: string, shell: CurlShell): Promise<void> {
		const request = requests.find((item) => item.id === id);
		if (!request) return;
		const failure = validationFailure(request);
		if (failure) {
			notify(failure, 'error');
			return;
		}
		await exportCurl(request, shell);
	}

	async function copyRawCurl(shell: CurlShell): Promise<void> {
		if (!active) return;
		const failure = validationFailure(active);
		if (failure) {
			notify(failure, 'error');
			return;
		}
		await exportCurl(active, shell);
	}

	async function downloadResponse(): Promise<void> {
		if (!active) return;
		const failure = validationFailure(active);
		if (failure) {
			notify(failure, 'error');
			return;
		}
		if (templatesNeedDesktop) {
			notify($t('vars.desktopOnlySend'), 'error');
			return;
		}
		// The name can come from the server's `content-disposition`, so it is reduced
		// to a base name before it reaches the save dialog or the browser download.
		const name = sharedFileName(responseView.attachmentName || 'response.bin');
		const input = {
			method: active.method,
			url: active.url,
			headers: active.headers,
			body: active.body,
			body_type: active.body_type,
			form: active.form,
			multipart: active.multipart,
			files: active.files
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
			notify($t('rest.downloaded', { name }), 'success');
		} catch (error) {
			notifyError(describeVarError(error, $t), $t('rest.downloadFailed'));
		} finally {
			downloading = false;
		}
	}

	// A drag measures through getBoundingClientRect, so a browser zoom or a fractional device
	// pixel ratio produces a fractional size; SQLite stores whole pixels, so a clamped size is
	// rounded here and the pane on screen is exactly the number that gets saved.
	function clampExplorer(value: number): number {
		const max = typeof window === 'undefined' ? 480 : Math.min(480, window.innerWidth - 640);
		return Math.round(Math.min(Math.max(value, 220), Math.max(240, max)));
	}

	function clampRequestWidth(value: number): number {
		const max =
			typeof window === 'undefined'
				? 1000
				: Math.max(380, window.innerWidth - explorerWidth - 340);
		return Math.round(Math.min(Math.max(value, 360), max));
	}

	function clampTopHeight(value: number): number {
		const max = typeof window === 'undefined' ? 700 : Math.max(180, window.innerHeight - 300);
		return Math.round(Math.min(Math.max(value, 160), max));
	}

	function startExplorerResize(event: PointerEvent): void {
		event.preventDefault();
		resizingExplorer = true;
		const startX = event.clientX;
		const startWidth = explorerWidth;
		const move = (moveEvent: PointerEvent) => {
			explorerWidth = clampExplorer(startWidth + moveEvent.clientX - startX);
		};
		const stop = () => {
			resizingExplorer = false;
			window.removeEventListener('pointermove', move);
			window.removeEventListener('pointerup', stop);
			void saveLayout(REST_EXPLORER_LAYOUT_KEY, { width: explorerWidth, height: null });
		};
		window.addEventListener('pointermove', move);
		window.addEventListener('pointerup', stop);
	}

	function startSplitResize(event: PointerEvent): void {
		event.preventDefault();
		resizingSplit = true;
		const startX = event.clientX;
		const startWidth = requestWidth;
		const move = (moveEvent: PointerEvent) => {
			requestWidth = clampRequestWidth(startWidth + moveEvent.clientX - startX);
		};
		const stop = () => {
			resizingSplit = false;
			window.removeEventListener('pointermove', move);
			window.removeEventListener('pointerup', stop);
			saveRequestLayout();
		};
		window.addEventListener('pointermove', move);
		window.addEventListener('pointerup', stop);
	}

	function startHeightResize(event: PointerEvent): void {
		event.preventDefault();
		resizingHeight = true;
		const startY = event.clientY;
		const startHeight = topHeight;
		const move = (moveEvent: PointerEvent) => {
			topHeight = clampTopHeight(startHeight + moveEvent.clientY - startY);
		};
		const stop = () => {
			resizingHeight = false;
			window.removeEventListener('pointermove', move);
			window.removeEventListener('pointerup', stop);
			saveRequestLayout();
		};
		window.addEventListener('pointermove', move);
		window.addEventListener('pointerup', stop);
	}

	// The explorer column is the page's own, so it is shared by every request; the two sizes of
	// the request/response area belong to the selected request and are stored under its id.
	function saveRequestLayout(): void {
		if (!active) return;
		void saveLayout(restRequestKey(active.id), { width: requestWidth, height: topHeight });
	}

	function onWindowResize(): void {
		explorerWidth = clampExplorer(explorerWidth);
		requestWidth = clampRequestWidth(requestWidth);
		topHeight = clampTopHeight(topHeight);
		void saveLayout(REST_EXPLORER_LAYOUT_KEY, { width: explorerWidth, height: null });
		saveRequestLayout();
	}

	onMount(() => {
		let cancelled = false;

		(async () => {
			try {
				const [loadedProjects, loadedRequests, stored, explorer] = await Promise.all([
					listRestProjects(),
					listRestRequests(),
					loadRestSelection(),
					loadLayout(REST_EXPLORER_LAYOUT_KEY)
				]);
				if (cancelled) return;
				if (explorer.width !== null) explorerWidth = clampExplorer(explorer.width);
				projects = loadedProjects;
				requests = loadedRequests;
				// Reopen where the user left off; ids of deleted data are dropped and the
				// first visible request is selected instead.
				const restored = resolveRestSelection(loadedProjects, loadedRequests, stored);
				// Seeded with the stored value, so the effect below rewrites the keys only
				// when the restore had to repair a selection pointing at deleted data.
				savedSelection = selectionKey(stored.project_id, stored.request_id);
				activeProjectId = restored.project_id;
				if (restored.request_id) selectRequest(restored.request_id);
				// The Raw tab substitutes plain variables, so their values are read once
				// at startup and again before an export.
				await refreshVars();
			} catch (error) {
				notifyError(error, $t('common.error'));
			} finally {
				if (!cancelled) {
					hydrated = true;
					loading = false;
				}
			}
		})();

		explorerWidth = clampExplorer(280);
		requestWidth = clampRequestWidth(Math.round((window.innerWidth - explorerWidth) * 0.48));
		topHeight = clampTopHeight(Math.round((window.innerHeight - 220) * 0.5));

		return () => {
			cancelled = true;
			if (saveTimer) clearTimeout(saveTimer);
		};
	});
</script>

<svelte:window onresize={onWindowResize} />

<div class="flex h-full min-h-0 gap-0 px-3 pb-3 pt-3">
	<div class="h-full min-h-0 shrink-0" style="width: {explorerWidth}px;">
		<RestExplorer
			{projects}
			requests={filteredRequests}
			{activeProjectId}
			{activeId}
			onSelectProject={selectProject}
			onCreateProject={createProject}
			onRenameProject={renameProject}
			onDeleteProject={deleteProject}
			onCreateRequest={createRequest}
			onImportCurl={importCurl}
			onSelectRequest={selectRequest}
			onExecuteRequest={executeRequestById}
			onCopyCurl={copyCurl}
			onRenameRequest={renameRequest}
			onDuplicateRequest={duplicateRequest}
			onDeleteRequest={deleteRequest}
		/>
	</div>

	<div
		class="resizer-v h-full shrink-0 {resizingExplorer ? 'active' : ''}"
		style="width: 10px;"
		role="separator"
		aria-orientation="vertical"
		aria-label={$t('rest.resizeExplorer')}
		onpointerdown={startExplorerResize}
	></div>

	<div class="flex min-h-0 min-w-0 flex-1 flex-col">
		<RestReqParamsUrl
			method={active?.method ?? 'GET'}
			url={active?.url ?? ''}
			disabled={!active}
			running={running}
			onmethod={(method) => patchActive({ method })}
			onurl={(url) => patchActive({ url })}
			onexecute={runRequest}
		/>

		{#if loading}
			<div
				class="flex min-h-0 flex-1 items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--panel-bg)]"
			>
				<p class="text-sm font-semibold text-[var(--text-muted)]">{$t('rest.loading')}</p>
			</div>
		{:else if !active}
			<div
				class="fade-in flex min-h-0 flex-1 flex-col items-center justify-center gap-4 rounded-lg border border-[var(--border)] bg-[var(--panel-bg)] px-6 text-center shadow-[var(--shadow)]"
			>
				<div
					class="flex h-16 w-16 items-center justify-center rounded-2xl bg-[var(--secondary-bg)] text-[var(--secondary-text)]"
				>
					<Icon name="globe" size={30} />
				</div>
				<div>
					<h1 class="text-xl font-bold text-[var(--text)]">{$t('rest.title')}</h1>
					<p class="mt-2 max-w-md text-sm text-[var(--text-muted)]">{$t('rest.emptyState')}</p>
				</div>
				<button
					type="button"
					onclick={createRequest}
					class="inline-flex items-center gap-2 rounded-full bg-[var(--accent)] px-5 py-2.5 text-sm font-bold text-[var(--accent-text)] transition-all duration-150 hover:scale-105 hover:bg-[var(--accent-hover)] active:scale-95"
				>
					<Icon name="plus" size={17} strokeWidth={2.4} />
					{$t('rest.createFirst')}
				</button>
			</div>
		{:else}
			<div
				class="grid min-h-0 flex-1"
				style="grid-template-columns: {requestWidth}px 10px minmax(320px, 1fr); grid-template-rows: minmax(0, 1fr);"
			>
				<div class="flex min-h-0 min-w-0 flex-col">
					<section
						class="flex min-h-0 flex-col overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--panel-bg)] shadow-[var(--shadow)]"
						style="height: {topHeight}px;"
					>
						<RestReqParamsCommon
							headers={active.headers}
							url={active.url}
							tab={requestTab}
							rawText={rawRequestText}
							hasTemplates={hasTemplates}
							ontab={setRequestTab}
							onheaders={onHeadersChange}
							onquery={onQueryChange}
							oncookies={onCookiesChange}
							oncopycurl={copyRawCurl}
						/>
					</section>

					<div
						class="resizer-h shrink-0 {resizingHeight ? 'active' : ''}"
						style="height: 12px;"
						role="separator"
						aria-orientation="horizontal"
						aria-label={$t('rest.resizeBody')}
						onpointerdown={startHeightResize}
					></div>

					<RestReqParamsBody
						bodyType={active.body_type}
						body={active.body}
						form={active.form}
						multipart={active.multipart}
						files={active.files}
						multipartTab={multipartTab}
						onbodytype={setBodyType}
						onbody={(body) => patchActive({ body })}
						onform={onFormChange}
						onmultipartfields={onMultipartFieldChange}
						onfiles={onMultipartFileChange}
						onmultiparttab={setMultipartTab}
					/>
				</div>

				<div
					class="resizer-v h-full {resizingSplit ? 'active' : ''}"
					role="separator"
					aria-orientation="vertical"
					aria-label={$t('rest.resizeResponse')}
					onpointerdown={startSplitResize}
				></div>

				<RestResponsePanel
					view={responseView}
					preview={previewEnabled}
					saveResponse={active.save_response}
					downloading={downloading}
					tab={responseTab}
					ontab={setResponseTab}
					ontogglesave={toggleSaveResponse}
					ontransform={transformResponse}
					onpreview={() => (previewEnabled = !previewEnabled)}
					ondownload={downloadResponse}
					oncopy={copyResponse}
					oncopyraw={copyRawResponse}
				/>
			</div>
		{/if}
	</div>

	{#if secureDialog}
		<div
			class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
			role="dialog"
			aria-modal="true"
			aria-labelledby="secure-templates-heading"
		>
			<div
				class="w-[460px] max-w-full rounded-xl border border-[var(--border-strong)] bg-[var(--panel-bg)] p-4 shadow-2xl"
			>
				<div class="flex items-start gap-3">
					<Icon
						name="warning"
						size={20}
						strokeWidth={1.9}
						class="mt-0.5 shrink-0 text-[var(--danger-text)]"
					/>
					<p id="secure-templates-heading" class="text-sm leading-relaxed text-[var(--text)]">
						{$t('vars.secureWarning')}
					</p>
				</div>
				<div class="mt-4 flex flex-wrap items-center gap-2">
					<button
						type="button"
						onclick={() => void resolveSecureExport(true)}
						class="rounded-full bg-[var(--accent)] px-4 py-1.5 text-xs font-bold text-[var(--accent-text)] transition-all duration-150 hover:scale-105 hover:bg-[var(--accent-hover)] active:scale-95"
					>
						{$t('vars.replace')}
					</button>
					<button
						type="button"
						onclick={() => void resolveSecureExport(false)}
						class="rounded-full bg-[var(--accent)] px-4 py-1.5 text-xs font-bold text-[var(--accent-text)] transition-all duration-150 hover:scale-105 hover:bg-[var(--accent-hover)] active:scale-95"
					>
						{$t('vars.keepTemplates')}
					</button>
					<button
						type="button"
						onclick={() => {
							pendingExport = null;
							secureDialog = false;
						}}
						class="rounded-full px-4 py-1.5 text-xs font-bold text-[var(--text-muted)] transition-all duration-150 hover:scale-105 hover:bg-[var(--panel-bg-alt)] active:scale-95"
					>
						{$t('common.cancel')}
					</button>
				</div>
			</div>
		</div>
	{/if}
</div>
