import {
	createRestProject,
	createRestRequest,
	deleteRestProject,
	deleteRestRequest,
	duplicateRestRequest,
	listRestProjects,
	listRestRequests,
	loadRestSelection,
	renameRestProject,
	renameRestRequest,
	resolveRestSelection,
	saveRestSelection
} from '$lib/services/rest';
import type { RestProject, RestRequest } from '$lib/services/rest';
import { get } from 'svelte/store';
import { t } from '$lib/stores/i18n';
import { notify, notifyError } from '$lib/stores/toast';
import { readClipboardText } from '$lib/utils/clipboard';
import { parseCurl } from '$lib/utils/curl/parse';

/** The request list, selection, autosave and run actions the explorer drives. */
interface ExplorerSource {
	hydrated: () => boolean;
	setHydrated: (value: boolean) => void;
	requests: () => RestRequest[];
	setRequests: (next: RestRequest[]) => void;
	addRequest: (row: RestRequest) => void;
	syncRow: (id: string, patch: Partial<RestRequest>) => void;
	syncActive: (patch: Partial<RestRequest>) => void;
	active: () => RestRequest | null;
	activeId: () => string | null;
	/** Opens a request and restores the pane sizes stored under its id. */
	selectRequest: (id: string) => void;
	clearActive: () => void;
	flushSave: (target: RestRequest | null) => Promise<void>;
	clearResponse: () => void;
	runRequest: () => Promise<void>;
	/** Applies the stored explorer-column width, already clamped. */
	loadExplorerWidth: () => Promise<void>;
	/** Reads the global variables so the Raw tab and an export are not stale. */
	refreshVars: () => Promise<void>;
}

/**
 * The explorer column: projects, the request list, the selection that outlives the
 * session, and the CRUD the row menus drive.
 */
export function createExplorerStore(source: ExplorerSource) {
	let projects = $state<RestProject[]>([]);
	let activeProjectId = $state<string | null>(null);
	let loading = $state(true);
	let cancelled = false;

	const filteredRequests = $derived(
		activeProjectId
			? source.requests().filter((request) => request.project_id === activeProjectId)
			: source.requests()
	);

	// Non-reactive: it records what is already persisted so the effect below does not
	// rewrite the same selection after the initial restore.
	let savedSelection = '';

	function selectionKey(projectId: string | null, requestId: string | null): string {
		return `${projectId ?? ''}|${requestId ?? ''}`;
	}

	// The explorer selection outlives the session: it goes to SQLite (and to
	// localStorage in the browser build) so the app reopens on the same project and request.
	$effect(() => {
		if (!source.hydrated()) return;
		const key = selectionKey(activeProjectId, source.activeId());
		if (key === savedSelection) return;
		savedSelection = key;
		void saveRestSelection({ project_id: activeProjectId, request_id: source.activeId() });
	});

	/** Reads projects, requests, the stored selection and the explorer column width. */
	async function load(): Promise<void> {
		loading = true;
		try {
			const [loadedProjects, loadedRequests, stored] = await Promise.all([
				listRestProjects(),
				listRestRequests(),
				loadRestSelection(),
				source.loadExplorerWidth()
			]);
			if (cancelled) return;
			projects = loadedProjects;
			source.setRequests(loadedRequests);
			// Reopen where the user left off; ids of deleted data are dropped and the
			// first visible request is selected instead.
			const restored = resolveRestSelection(loadedProjects, loadedRequests, stored);
			// Seeded with the stored value, so the effect below rewrites the keys only
			// when the restore had to repair a selection pointing at deleted data.
			savedSelection = selectionKey(stored.project_id, stored.request_id);
			activeProjectId = restored.project_id;
			if (restored.request_id) source.selectRequest(restored.request_id);
			// The Raw tab substitutes plain variables, so their values are read once
			// at startup and again before an export.
			await source.refreshVars();
		} catch (error) {
			notifyError(error, get(t)('common.error'));
		} finally {
			if (!cancelled) {
				source.setHydrated(true);
				loading = false;
			}
		}
	}

	function dispose(): void {
		cancelled = true;
	}

	function selectProject(id: string | null): void {
		activeProjectId = id;
		const active = source.active();
		if (id && active && active.project_id !== id) {
			void source.flushSave(active);
			source.clearActive();
			source.clearResponse();
		}
	}

	async function createProject(name: string): Promise<void> {
		try {
			const project = await createRestProject(name);
			projects = [...projects, project];
			activeProjectId = project.id;
		} catch (error) {
			notifyError(error, get(t)('common.error'));
		}
	}

	async function renameProject(id: string, name: string): Promise<void> {
		try {
			await renameRestProject(id, name);
			projects = projects.map((project) =>
				project.id === id ? { ...project, name } : project
			);
		} catch (error) {
			notifyError(error, get(t)('common.error'));
		}
	}

	async function deleteProject(id: string): Promise<void> {
		try {
			await deleteRestProject(id);
			projects = projects.filter((project) => project.id !== id);
			source.setRequests(
				source.requests().map((request) =>
					request.project_id === id ? { ...request, project_id: null } : request
				)
			);
			if (source.active()?.project_id === id) source.syncActive({ project_id: null });
			if (activeProjectId === id) activeProjectId = null;
			notify(get(t)('rest.projectDeleted'), 'info');
		} catch (error) {
			notifyError(error, get(t)('common.error'));
		}
	}

	async function createRequest(): Promise<void> {
		const active = source.active();
		if (active) void source.flushSave(active);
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
			source.addRequest(created);
			source.selectRequest(created.id);
		} catch (error) {
			notifyError(error, get(t)('common.error'));
		}
	}

	async function duplicateRequest(id: string): Promise<void> {
		try {
			const copy = await duplicateRestRequest(id);
			source.addRequest(copy);
			source.selectRequest(copy.id);
		} catch (error) {
			notifyError(error, get(t)('common.error'));
		}
	}

	async function renameRequest(id: string, name: string): Promise<void> {
		try {
			await renameRestRequest(id, name);
			source.syncRow(id, { name });
		} catch (error) {
			notifyError(error, get(t)('common.error'));
		}
	}

	async function deleteRequest(id: string): Promise<void> {
		// The pending autosave must land before the row goes away: `update_rest_request`
		// refuses an unknown id, so a racing save would surface as a failed update.
		const active = source.active();
		if (active?.id === id) await source.flushSave(active);
		try {
			await deleteRestRequest(id);
			const remaining = source.requests().filter((request) => request.id !== id);
			source.setRequests(remaining);
			if (source.activeId() === id) {
				source.clearActive();
				source.clearResponse();
				if (remaining.length > 0) source.selectRequest(remaining[0].id);
			}
		} catch (error) {
			notifyError(error, get(t)('common.error'));
		}
	}

	async function executeRequestById(id: string): Promise<void> {
		source.selectRequest(id);
		await source.runRequest();
	}

	async function importCurl(): Promise<void> {
		let text = '';
		try {
			text = await readClipboardText();
		} catch (error) {
			notifyError(error, get(t)('rest.clipboardUnavailable'));
			return;
		}
		if (!text.trim()) {
			notify(get(t)('rest.clipboardEmpty'), 'error');
			return;
		}
		const parsed = parseCurl(text);
		if (!parsed) {
			notify(get(t)('rest.importInvalid'), 'error');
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
			source.addRequest(created);
			source.selectRequest(created.id);
			notify(get(t)('rest.imported'), 'success');
		} catch (error) {
			notifyError(error, get(t)('common.error'));
		}
	}

	return {
		get projects() {
			return projects;
		},
		get activeProjectId() {
			return activeProjectId;
		},
		get loading() {
			return loading;
		},
		get filteredRequests() {
			return filteredRequests;
		},
		load,
		dispose,
		selectProject,
		createProject,
		renameProject,
		deleteProject,
		createRequest,
		duplicateRequest,
		renameRequest,
		deleteRequest,
		executeRequestById,
		importCurl
	};
}
