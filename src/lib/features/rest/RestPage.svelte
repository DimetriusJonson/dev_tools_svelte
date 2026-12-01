<script lang="ts">
	import { onMount } from 'svelte';
	import Icon from '$lib/components/Icon.svelte';
	import SecureExportDialog from '$lib/components/SecureExportDialog.svelte';
	import RestExplorer from './components/RestExplorer.svelte';
	import RestReqParamsUrl from './components/RestReqParamsUrl.svelte';
	import RestReqParamsCommon from './components/RestReqParamsCommon.svelte';
	import RestReqParamsBody from './components/RestReqParamsBody.svelte';
	import RestResponsePanel from './components/RestResponse.svelte';
	import { t } from '$lib/stores/i18n';
	import { createRequestStore } from './request-store.svelte';
	import { createExplorerStore } from './explorer-store.svelte';
	import { createResponseStore } from './response-store.svelte';
	import { createVarsStore } from './vars-store.svelte';
	import { createCurlExport } from './curl-export.svelte';
	import { createLayoutStore } from './layout-store.svelte';

	// The page owns no state of its own: it wires the six modules of this feature and
	// lays their values out. Each module keeps what its panel edits, so the components
	// below stay controlled — props down, callbacks up, no IPC.
	const request = createRequestStore({
		// A request owns its stored answer and its pane sizes, so opening one tells both.
		onSelect: (row) => {
			response.openFor(row);
			layout.restore(row.id);
		}
	});

	const vars = createVarsStore({
		active: () => request.active,
		response: () => response.response
	});

	const layout = createLayoutStore({
		activeId: () => request.activeId,
		active: () => request.active
	});

	const response = createResponseStore({
		active: () => request.active,
		activeId: () => request.activeId,
		patchActive: (patch) => request.patchActive(patch),
		syncRow: (id, patch) => request.syncRow(id, patch),
		flushSave: (target) => request.flushSave(target),
		setResponseTab: (tab) => request.setResponseTab(tab),
		needsDesktop: () => vars.templatesNeedDesktop
	});

	const curl = createCurlExport({
		requests: () => request.requests,
		active: () => request.active,
		vars: () => vars.vars,
		refreshVars: () => vars.refresh(),
		revealSecure: (row) => vars.revealSecure(row)
	});

	const explorer = createExplorerStore({
		hydrated: () => request.hydrated,
		setHydrated: (value) => (request.hydrated = value),
		requests: () => request.requests,
		setRequests: (next) => request.setRequests(next),
		addRequest: (row) => request.addRequest(row),
		syncRow: (id, patch) => request.syncRow(id, patch),
		syncActive: (patch) => request.syncActive(patch),
		active: () => request.active,
		activeId: () => request.activeId,
		selectRequest: (id) => request.selectRequest(id),
		clearActive: () => request.clearActive(),
		flushSave: (target) => request.flushSave(target),
		clearResponse: () => response.clear(),
		runRequest: () => response.run(),
		loadExplorerWidth: () => layout.loadExplorerWidth(),
		refreshVars: () => vars.refresh()
	});

	const projects = $derived(explorer.projects);
	const filteredRequests = $derived(explorer.filteredRequests);
	const activeProjectId = $derived(explorer.activeProjectId);
	const loading = $derived(explorer.loading);
	const selectProject = explorer.selectProject;
	const createProject = explorer.createProject;
	const renameProject = explorer.renameProject;
	const deleteProject = explorer.deleteProject;
	const duplicateRequest = explorer.duplicateRequest;
	const renameRequest = explorer.renameRequest;
	const deleteRequest = explorer.deleteRequest;
	const createRequest = explorer.createRequest;
	const importCurl = explorer.importCurl;
	const executeRequestById = explorer.executeRequestById;

	const active = $derived(request.active);
	const activeId = $derived(request.activeId);
	const selectRequest = request.selectRequest;
	const patchActive = request.patchActive;
	const requestTab = $derived(request.requestTab);
	const multipartTab = $derived(request.multipartTab);
	const responseTab = $derived(request.responseTab);
	const setRequestTab = request.setRequestTab;
	const setMultipartTab = request.setMultipartTab;
	const setResponseTab = request.setResponseTab;
	const setBodyType = request.setBodyType;
	const onHeadersChange = request.applyHeaders;
	const onQueryChange = request.applyQuery;
	const onCookiesChange = request.applyCookies;
	const onFormChange = request.applyForm;
	const onMultipartFieldChange = request.applyMultipartFields;
	const onMultipartFileChange = request.applyMultipartFiles;

	const running = $derived(response.running);
	const aborting = $derived(response.aborting);
	const downloading = $derived(response.downloading);
	const responseView = $derived(response.responseView);
	const previewEnabled = $derived(response.previewEnabled);
	const runRequest = response.run;
	const downloadResponse = response.download;
	const transformResponse = response.transform;
	const toggleSaveResponse = response.toggleSaveResponse;
	const copyResponse = response.copyResponse;
	const copyRawResponse = response.copyRawResponse;

	const rawRequestText = $derived(vars.rawRequestText);
	const hasTemplates = $derived(vars.hasTemplates);

	const secureDialog = $derived(curl.secureDialog);
	const copyCurl = curl.copyCurl;
	const copyRawCurl = curl.copyRawCurl;

	const explorerWidth = $derived(layout.explorerWidth);
	const requestWidth = $derived(layout.requestWidth);
	const topHeight = $derived(layout.topHeight);
	const resizingExplorer = $derived(layout.resizingExplorer);
	const resizingSplit = $derived(layout.resizingSplit);
	const resizingHeight = $derived(layout.resizingHeight);
	const startExplorerResize = layout.startExplorerResize;
	const startSplitResize = layout.startSplitResize;
	const startHeightResize = layout.startHeightResize;
	const onWindowResize = layout.onWindowResize;

	onMount(() => {
		layout.initialSizes();
		void explorer.load();

		return () => {
			explorer.dispose();
			request.cancelSave();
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
					onpreview={() => (response.previewEnabled = !response.previewEnabled)}
					ondownload={downloadResponse}
					oncopy={copyResponse}
					oncopyraw={copyRawResponse}
				/>
			</div>
		{/if}
	</div>

	{#if secureDialog}
		<SecureExportDialog
			onreplace={() => void curl.resolveSecureExport(true)}
			onkeep={() => void curl.resolveSecureExport(false)}
			oncancel={() => curl.cancelExport()}
		/>
	{/if}
</div>
