<script lang="ts">
	import Icon from '$lib/components/Icon.svelte';
	import { t } from '$lib/stores/i18n';
	import { notify } from '$lib/stores/toast';
	import { copyText } from '$lib/utils/clipboard';
	import { formatContent } from '$lib/utils/formatters';
	import { validationMessage } from '$lib/utils/validation';
	import type { CurlShell, RestProperty, ValidationIssue } from '$lib/utils/http/types';
	import { REQUEST_TABS, TAB_LABELS, type RequestTab } from '../constants';
	import WsdlOperRequestBody from './WsdlOperRequestBody.svelte';
	import WsdlOperRequestHeaders from './WsdlOperRequestHeaders.svelte';
	import WsdlOperRequestRaw from './WsdlOperRequestRaw.svelte';

	let {
		tab = 'xml',
		ontab,
		headerIssues = [],
		body = '',
		onbody,
		canReset = false,
		onresettemplate,
		headerRows = [],
		onheaders,
		fieldHint,
		isLocked,
		lockedTitle = '',
		rawText = '',
		hasTemplates = false,
		oncurl
	}: {
		tab?: RequestTab;
		ontab: (tab: RequestTab) => void;
		/** Header rows that break the RFC; the dot on the `Headers` tab reads them. */
		headerIssues?: ValidationIssue[];
		body?: string;
		onbody: (value: string) => void;
		/** The operation has an input element, so its template can be restored. */
		canReset?: boolean;
		onresettemplate: () => void;
		headerRows?: RestProperty[];
		onheaders: (rows: RestProperty[]) => void;
		fieldHint?: (field: 'name' | 'value', row: RestProperty, index: number) => string | null;
		isLocked?: (row: RestProperty) => boolean;
		lockedTitle?: string;
		/** The exchange the Send button produces, or the dump the last call stored. */
		rawText?: string;
		hasTemplates?: boolean;
		oncurl: (shell: CurlShell) => void;
	} = $props();

	// The export dropdown next to the copy button. Only one floating panel is on screen,
	// so its trigger closes it too, and the window handlers below dismiss it elsewhere.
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

	function runCurlMenuAction(shell: CurlShell): void {
		oncurl(shell);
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

	function formatRequest(): void {
		try {
			onbody(
				formatContent('xml', body, {
					indent: 4,
					doFormat: true,
					doUnescape: false
				})
			);
		} catch {
			notify($t('formatter.invalid'), 'error');
		}
	}

	async function copyRawRequest(): Promise<void> {
		if (rawText) await copyText(rawText);
	}
</script>

<svelte:window onclick={onWindowClick} onkeydown={onWindowKeydown} />

<div
	class="flex min-h-0 min-w-0 flex-col overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--panel-bg)] shadow-[var(--shadow)]"
>
	<div class="flex h-11 shrink-0 items-center gap-1 border-b border-[var(--border)] px-2">
		<span class="mr-1 text-sm font-bold text-[var(--text)]">{$t('wsdl.request')}</span>
		{#each REQUEST_TABS as item (item)}
			<button
				type="button"
				onclick={() => ontab(item)}
				class="flex items-center gap-1 rounded-md px-3 py-1.5 text-sm font-bold transition-colors duration-150 {tab ===
				item
					? 'bg-[var(--panel-bg-alt)] text-[var(--text)]'
					: 'text-[var(--text-muted)] hover:text-[var(--text)]'}"
			>
				{$t(TAB_LABELS[item])}
				{#if item === 'headers' && headerIssues.length}
					<span
						class="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--danger)]"
						title={validationMessage(headerIssues[0], $t)}
					></span>
				{/if}
			</button>
		{/each}

		<div class="ml-auto flex items-center gap-1">
			{#if tab === 'xml'}
				<button
					type="button"
					onclick={formatRequest}
					class="flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-muted)] transition-all duration-150 hover:scale-110 hover:bg-white/5 hover:text-[var(--text)] active:scale-95"
					title={$t('common.format')}
					aria-label={$t('common.format')}
				>
					<Icon name="alignLeft" size={18} strokeWidth={1.9} />
				</button>
				<button
					type="button"
					onclick={onresettemplate}
					disabled={!canReset}
					class="flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-muted)] transition-all duration-150 hover:scale-110 hover:bg-white/5 hover:text-[var(--text)] active:scale-95 disabled:opacity-40"
					title={$t('wsdl.resetTemplate')}
					aria-label={$t('wsdl.resetTemplate')}
				>
					<Icon name="refresh" size={18} strokeWidth={1.9} />
				</button>
			{:else if tab === 'raw'}
				<button
					type="button"
					onclick={() => void copyRawRequest()}
					disabled={!rawText}
					class="flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-muted)] transition-all duration-150 hover:scale-110 hover:bg-white/5 hover:text-[var(--text)] active:scale-95 disabled:opacity-40"
					title={$t('common.copy')}
					aria-label={$t('common.copy')}
				>
					<Icon name="copy" size={18} strokeWidth={1.9} />
				</button>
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
							onclick={() => runCurlMenuAction('posix')}
							class="block w-full px-3 py-2 text-left text-sm font-semibold text-[var(--text)] transition-colors hover:bg-[var(--accent)] hover:text-[var(--accent-text)]"
							role="menuitem"
						>
							{$t('rest.copyCurlPosix')}
						</button>
						<button
							type="button"
							onclick={() => runCurlMenuAction('windows')}
							class="block w-full px-3 py-2 text-left text-sm font-semibold text-[var(--text)] transition-colors hover:bg-[var(--accent)] hover:text-[var(--accent-text)]"
							role="menuitem"
						>
							{$t('rest.copyCurlWindows')}
						</button>
					</div>
				{/if}
			{/if}
		</div>
	</div>

	<div class="min-h-0 flex-1 overflow-hidden">
		{#if tab === 'xml'}
			<WsdlOperRequestBody value={body} onchange={onbody} />
		{:else if tab === 'headers'}
			<WsdlOperRequestHeaders
				rows={headerRows}
				onchange={onheaders}
				{fieldHint}
				{isLocked}
				{lockedTitle}
			/>
		{:else}
			<WsdlOperRequestRaw text={rawText} {hasTemplates} />
		{/if}
	</div>
</div>
