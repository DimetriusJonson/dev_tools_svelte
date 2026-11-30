<script lang="ts">
	import CodeMirrorEditor from '$lib/components/CodeMirrorEditor.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import { t } from '$lib/stores/i18n';
	import { isDark } from '$lib/stores/theme';
	import { notify } from '$lib/stores/toast';
	import { copyText } from '$lib/utils/clipboard';
	import { formatContent } from '$lib/utils/formatters';
	import { formatRestSize, formatRestTime } from '$lib/utils/http/raw-dump';

	let {
		status = null,
		size = 0,
		time = null,
		language = null,
		body = '',
		isAttachment = false,
		isBinary = false,
		attachmentName = '',
		canFormat = false,
		showSaveCheckbox = false,
		saveResponse = false,
		ontogglesave,
		downloading = false,
		ondownload
	}: {
		status?: number | null;
		size?: number;
		time?: number | null;
		language?: 'json' | 'xml' | 'html' | 'text' | null;
		/** The bytes as received: the live answer, or the one stored for this operation. */
		body?: string;
		isAttachment?: boolean;
		isBinary?: boolean;
		attachmentName?: string;
		canFormat?: boolean;
		showSaveCheckbox?: boolean;
		saveResponse?: boolean;
		ontogglesave: (checked: boolean) => void;
		downloading?: boolean;
		ondownload: () => void;
	} = $props();

	const dark = $derived($isDark);

	// The editable mirror of the received bytes: `Format` and `Unescape` rewrite only what
	// this tab shows, so the stored body and the `Raw` dump keep the exchange as it arrived.
	let text = $state('');
	$effect(() => {
		text = body;
	});

	const hasText = $derived(text.length > 0);

	function transform(kind: 'format' | 'unescape'): void {
		if (language !== 'json' && language !== 'xml') return;
		try {
			text = formatContent(language, text, {
				indent: 4,
				doFormat: kind === 'format',
				doUnescape: kind === 'unescape'
			});
		} catch {
			notify($t('formatter.invalid'), 'error');
		}
	}

	async function copyResponse(): Promise<void> {
		if (text) await copyText(text);
	}
</script>

<div
	class="flex min-h-11 shrink-0 flex-wrap items-center gap-x-4 gap-y-1 border-b border-[var(--border)] px-3 py-1.5"
>
	<span class="text-xs font-semibold text-[var(--text-muted)]">
		{$t('rest.status')}:
		<span class="ml-1 text-sm font-bold text-[var(--text)]">
			{status ?? '—'}
		</span>
	</span>
	<span class="text-xs font-semibold text-[var(--text-muted)]">
		{$t('rest.size')}:
		<span class="ml-1 text-sm font-bold text-[var(--text)]">
			{formatRestSize(size)}
		</span>
	</span>
	<span class="text-xs font-semibold text-[var(--text-muted)]">
		{$t('rest.time')}:
		<span class="ml-1 text-sm font-bold text-[var(--text)]">
			{time === null ? '—' : formatRestTime(time)}
		</span>
	</span>

	{#if showSaveCheckbox}
		<label
			class="flex cursor-pointer select-none items-center gap-1.5 text-xs font-semibold text-[var(--text)]"
		>
			<input
				type="checkbox"
				checked={saveResponse}
				onchange={(event) => ontogglesave((event.currentTarget as HTMLInputElement).checked)}
				class="h-4 w-4 accent-[var(--accent)]"
			/>
			{$t('rest.save')}
		</label>
	{/if}

	<div class="ml-auto flex items-center gap-1">
		{#if canFormat}
			<button
				type="button"
				onclick={() => transform('format')}
				disabled={!hasText}
				class="flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-muted)] transition-all duration-150 hover:scale-110 hover:bg-white/5 hover:text-[var(--text)] active:scale-95 disabled:opacity-40"
				title={$t('common.format')}
				aria-label={$t('common.format')}
			>
				<Icon name="alignLeft" size={18} strokeWidth={1.9} />
			</button>
			<button
				type="button"
				onclick={() => transform('unescape')}
				disabled={!hasText}
				class="flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-muted)] transition-all duration-150 hover:scale-110 hover:bg-white/5 hover:text-[var(--text)] active:scale-95 disabled:opacity-40"
				title={$t('formatter.unescape')}
				aria-label={$t('formatter.unescape')}
			>
				<Icon name="eraser" size={18} strokeWidth={1.9} />
			</button>
		{/if}
		{#if isAttachment || isBinary}
			<button
				type="button"
				onclick={ondownload}
				disabled={downloading}
				class="flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-muted)] transition-all duration-150 hover:scale-110 hover:bg-white/5 hover:text-[var(--text)] active:scale-95 disabled:opacity-40"
				title={$t('rest.download')}
				aria-label={$t('rest.download')}
			>
				<Icon name="download" size={18} strokeWidth={1.9} />
			</button>
		{/if}
		<button
			type="button"
			onclick={() => void copyResponse()}
			disabled={!hasText}
			class="flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-muted)] transition-all duration-150 hover:scale-110 hover:bg-white/5 hover:text-[var(--text)] active:scale-95 disabled:opacity-40"
			title={$t('common.copy')}
			aria-label={$t('common.copy')}
		>
			<Icon name="copy" size={18} strokeWidth={1.9} />
		</button>
	</div>
</div>

<div class="min-h-0 flex-1">
	{#if isAttachment || isBinary}
		<div class="flex h-full flex-col items-center justify-center gap-3 px-6 text-center">
			<div
				class="flex h-14 w-14 items-center justify-center rounded-2xl bg-[var(--secondary-bg)] text-[var(--secondary-text)]"
			>
				<Icon name="file" size={26} />
			</div>
			<p class="text-sm font-bold text-[var(--text)]">
				{isAttachment ? $t('rest.attachment') : $t('rest.binary')}
			</p>
			<p class="max-w-sm text-xs text-[var(--text-muted)]">
				{isAttachment ? $t('rest.attachmentHint') : $t('rest.binaryHint')}
			</p>
			{#if attachmentName}
				<p class="max-w-full truncate text-xs font-semibold text-[var(--text)]">
					{attachmentName}
				</p>
			{/if}
			<button
				type="button"
				onclick={ondownload}
				disabled={downloading}
				class="inline-flex items-center gap-2 rounded-full bg-[var(--accent)] px-5 py-2.5 text-sm font-bold text-[var(--accent-text)] transition-all duration-150 hover:scale-105 hover:bg-[var(--accent-hover)] active:scale-95 disabled:opacity-50"
			>
				<Icon name="download" size={17} />
				{$t('rest.download')}
			</button>
		</div>
	{:else if !hasText}
		<div class="flex h-full items-center justify-center px-6 text-center">
			<p class="text-sm font-semibold text-[var(--text-muted)]">
				{$t('wsdl.noResponse')}
			</p>
		</div>
	{:else}
		<CodeMirrorEditor
			value={text}
			language={language ?? 'text'}
			{dark}
			readonly={true}
			ariaLabel={$t('wsdl.response')}
		/>
	{/if}
</div>
