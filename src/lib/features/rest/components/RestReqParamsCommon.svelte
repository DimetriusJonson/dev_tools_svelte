<script lang="ts">
	import CodeMirrorEditor from '$lib/components/CodeMirrorEditor.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import PropertyEditor from '$lib/components/PropertyEditor.svelte';
	import { t } from '$lib/stores/i18n';
	import { isDark } from '$lib/stores/theme';
	import { parseCookies } from '$lib/utils/http/cookies';
	import { parseQuery, updateUrlQuery } from '$lib/utils/http/query';
	import {
		validateProperties,
		validateQueryUrl
	} from '$lib/utils/validation/rules';
	import { propertyFieldHint, validationMessage } from '$lib/utils/validation';
	import type { RequestTab } from '$lib/services/rest';
	import type { RestProperty } from '$lib/utils/http/types';

	let {
		headers = [],
		url = '',
		tab = 'headers',
		rawText = '',
		hasTemplates = false,
		ontab,
		onheaders,
		onquery,
		oncookies,
		oncopycurl
	}: {
		headers?: RestProperty[];
		url?: string;
		tab?: RequestTab;
		rawText?: string;
		hasTemplates?: boolean;
		ontab: (tab: RequestTab) => void;
		onheaders: (rows: RestProperty[]) => void;
		onquery: (rows: RestProperty[]) => void;
		oncookies: (rows: RestProperty[]) => void;
		oncopycurl: (shell: 'posix' | 'windows') => void;
	} = $props();

	const dark = $derived($isDark);

	const queryRows = $derived(parseQuery(url));
	const cookieRows = $derived(parseCookies(headers));

	const headerIssues = $derived(validateProperties('header', headers));
	const queryIssues = $derived(validateQueryUrl(url));
	const cookieIssues = $derived(validateProperties('cookie', cookieRows));

	/** Cell-level hints for PropertyEditor: a localized reason, or `null` when valid. */
	function hintFor(kind: 'header' | 'query' | 'cookie') {
		return (field: 'name' | 'value', row: RestProperty, index: number): string | null => {
			// Query rows are decoded, so the raw URL decides which row is at fault.
			if (kind === 'query') {
				const issue = validateQueryUrl(url).find((item) => item.row === index && item.field === field);
				return issue ? validationMessage(issue, $t) : null;
			}
			// A name is mandatory: the row is dropped on persistence and on the wire, so a
			// value with a blank name would silently never be sent. `propertyFieldHint`
			// checks that first, and it also covers the add-row draft (`index === -1`).
			return propertyFieldHint(kind, field, row, index, $t);
		};
	}

	// The cURL export dropdown next to the copy button on the request `Raw` tab.
	let curlMenu = $state<{ x: number; y: number } | null>(null);

	function openCurlMenu(event: MouseEvent): void {
		event.stopPropagation();
		if (curlMenu) {
			curlMenu = null;
			return;
		}
		const target = event.currentTarget as HTMLElement;
		const rect = target.getBoundingClientRect();
		curlMenu = {
			x: Math.max(8, Math.min(rect.left, window.innerWidth - 228)),
			y: Math.min(rect.bottom + 4, window.innerHeight - 150)
		};
	}

	function closeCurlMenu(): void {
		curlMenu = null;
	}

	function runCurlMenuAction(action: () => void): void {
		action();
		curlMenu = null;
	}

	function onWindowClick(event: MouseEvent): void {
		const target = event.target as HTMLElement | null;
		if (target && !target.isConnected) return;
		if (target?.closest('[role="menu"], [role="dialog"]')) return;
		curlMenu = null;
	}

	function onWindowKeydown(event: KeyboardEvent): void {
		if (event.key === 'Escape') curlMenu = null;
	}
</script>

<svelte:window onclick={onWindowClick} onkeydown={onWindowKeydown} />

<section class="flex min-h-0 flex-col overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--panel-bg)] shadow-[var(--shadow)]">
	<div class="flex h-11 shrink-0 items-center gap-1 border-b border-[var(--border)] px-2">
		<button
			type="button"
			onclick={() => ontab('headers')}
			class="flex items-center gap-1 rounded-md px-3 py-1.5 text-sm font-bold transition-colors duration-150 {tab ===
			'headers'
				? 'bg-[var(--panel-bg-alt)] text-[var(--text)]'
				: 'text-[var(--text-muted)] hover:text-[var(--text)]'}"
		>
			{$t('rest.tabHeaders')}
			{#if headerIssues.length}
				<span
					class="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--danger)]"
					title={validationMessage(headerIssues[0], $t)}
				></span>
			{/if}
		</button>
		<button
			type="button"
			onclick={() => ontab('query')}
			class="flex items-center gap-1 rounded-md px-3 py-1.5 text-sm font-bold transition-colors duration-150 {tab ===
			'query'
				? 'bg-[var(--panel-bg-alt)] text-[var(--text)]'
				: 'text-[var(--text-muted)] hover:text-[var(--text)]'}"
		>
			{$t('rest.tabQuery')}
			{#if queryIssues.length}
				<span
					class="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--danger)]"
					title={validationMessage(queryIssues[0], $t)}
				></span>
			{/if}
		</button>
		<button
			type="button"
			onclick={() => ontab('cookies')}
			class="flex items-center gap-1 rounded-md px-3 py-1.5 text-sm font-bold transition-colors duration-150 {tab ===
			'cookies'
				? 'bg-[var(--panel-bg-alt)] text-[var(--text)]'
				: 'text-[var(--text-muted)] hover:text-[var(--text)]'}"
		>
			{$t('rest.tabCookies')}
			{#if cookieIssues.length}
				<span
					class="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--danger)]"
					title={validationMessage(cookieIssues[0], $t)}
				></span>
			{/if}
		</button>
		<button
			type="button"
			onclick={() => ontab('raw')}
			title={$t('rest.rawRequestHint')}
			class="rounded-md px-3 py-1.5 text-sm font-bold transition-colors duration-150 {tab ===
			'raw'
				? 'bg-[var(--panel-bg-alt)] text-[var(--text)]'
				: 'text-[var(--text-muted)] hover:text-[var(--text)]'}"
		>
			{$t('rest.rawRequest')}
		</button>
	</div>

	{#if tab === 'raw'}
		<div class="flex min-h-0 flex-1 flex-col gap-2 p-2">
			<div class="ml-auto flex shrink-0 flex-wrap items-center gap-2">
				<button
					type="button"
					onclick={openCurlMenu}
					class="flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-muted)] transition-all duration-150 hover:scale-110 hover:bg-white/5 hover:text-[var(--text)] active:scale-95"
					title={$t('rest.curlMenu')}
					aria-label={$t('rest.curlMenu')}
				>
					<Icon name="more" size={18} strokeWidth={3} />
				</button>
				{#if curlMenu}
					<div
						class="fixed z-50 w-40 overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--panel-bg)] py-1 shadow-2xl"
						style="left: {curlMenu.x}px; top: {curlMenu.y}px;"
						role="menu"
					>
						<button
							type="button"
							onclick={() => runCurlMenuAction(() => void oncopycurl('posix'))}
							class="block w-full px-3 py-2 text-left text-sm font-semibold text-[var(--text)] transition-colors hover:bg-[var(--accent)] hover:text-[var(--accent-text)]"
							role="menuitem"
						>
							{$t('rest.copyCurlPosix')}
						</button>
						<button
							type="button"
							onclick={() => runCurlMenuAction(() => void oncopycurl('windows'))}
							class="block w-full px-3 py-2 text-left text-sm font-semibold text-[var(--text)] transition-colors hover:bg-[var(--accent)] hover:text-[var(--accent-text)]"
							role="menuitem"
						>
							{$t('rest.copyCurlWindows')}
						</button>
					</div>
				{/if}
			</div>
			{#if hasTemplates}
				<p class="shrink-0 text-xs leading-relaxed text-[var(--text-muted)]">
					{$t('vars.rawHint')}
				</p>
			{/if}
			<div class="min-h-0 flex-1">
				<CodeMirrorEditor
					value={rawText}
					language="text"
					{dark}
					readonly={true}
					ariaLabel={$t('rest.rawRequestHint')}
				/>
			</div>
		</div>
	{:else}
		<div class="min-h-0 flex-1 p-2">
			{#if tab === 'headers'}
				<PropertyEditor
					rows={headers}
					onchange={onheaders}
					fieldHint={hintFor('header')}
					nameLabel={$t('rest.headerName')}
					valueLabel={$t('rest.headerValue')}
					namePlaceholder={$t('rest.headerName')}
					valuePlaceholder={$t('rest.headerValue')}
					addLabel={$t('rest.addProperty')}
					removeLabel={$t('rest.removeProperty')}
					headerAutocomplete={true}
				/>
			{:else if tab === 'query'}
				<PropertyEditor
					rows={queryRows}
					onchange={onquery}
					fieldHint={hintFor('query')}
					nameLabel={$t('rest.paramName')}
					valueLabel={$t('rest.paramValue')}
					namePlaceholder={$t('rest.paramName')}
					valuePlaceholder={$t('rest.paramValue')}
					addLabel={$t('rest.addProperty')}
					removeLabel={$t('rest.removeProperty')}
				/>
			{:else}
				<PropertyEditor
					rows={cookieRows}
					onchange={oncookies}
					fieldHint={hintFor('cookie')}
					nameLabel={$t('rest.cookieName')}
					valueLabel={$t('rest.cookieValue')}
					namePlaceholder={$t('rest.cookieName')}
					valuePlaceholder={$t('rest.cookieValue')}
					addLabel={$t('rest.addProperty')}
					removeLabel={$t('rest.removeProperty')}
				/>
			{/if}
		</div>
	{/if}
</section>
