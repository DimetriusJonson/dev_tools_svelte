<script lang="ts">
	import CodeMirrorEditor from '$lib/components/CodeMirrorEditor.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import { t } from '$lib/stores/i18n';
	import { isDark } from '$lib/stores/theme';
	import { formatRestSize, formatRestTime } from '$lib/utils/http/raw-dump';
	import type { ResponseTab } from '$lib/services/rest';
	import type { RestResponseView } from '../RestResponseView';

	let {
		view,
		preview = false,
		saveResponse = false,
		downloading = false,
		tab = 'response',
		ontab,
		ontogglesave,
		ontransform,
		onpreview,
		ondownload,
		oncopy,
		oncopyraw
	}: {
		view: RestResponseView;
		preview?: boolean;
		saveResponse?: boolean;
		downloading?: boolean;
		tab?: ResponseTab;
		ontab: (tab: ResponseTab) => void;
		ontogglesave: (checked: boolean) => void;
		ontransform: (kind: 'format' | 'unescape') => void;
		onpreview: () => void;
		ondownload: () => void;
		oncopy: () => void;
		oncopyraw: () => void;
	} = $props();

	const dark = $derived($isDark);
</script>

<section class="flex min-h-0 min-w-0 flex-col overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--panel-bg)] shadow-[var(--shadow)]">
	<div class="flex h-11 shrink-0 items-center gap-1 border-b border-[var(--border)] px-2">
		<button
			type="button"
			onclick={() => ontab('response')}
			class="rounded-md px-3 py-1.5 text-sm font-bold transition-colors duration-150 {tab ===
			'response'
				? 'bg-[var(--panel-bg-alt)] text-[var(--text)]'
				: 'text-[var(--text-muted)] hover:text-[var(--text)]'}"
		>
			{$t('rest.response')}
		</button>
		<button
			type="button"
			onclick={() => ontab('headers')}
			class="rounded-md px-3 py-1.5 text-sm font-bold transition-colors duration-150 {tab ===
			'headers'
				? 'bg-[var(--panel-bg-alt)] text-[var(--text)]'
				: 'text-[var(--text-muted)] hover:text-[var(--text)]'}"
		>
			{$t('rest.tabHeaders')}
		</button>
		<button
			type="button"
			onclick={() => ontab('raw')}
			title={$t('rest.rawResponseHint')}
			class="rounded-md px-3 py-1.5 text-sm font-bold transition-colors duration-150 {tab ===
			'raw'
				? 'bg-[var(--panel-bg-alt)] text-[var(--text)]'
				: 'text-[var(--text-muted)] hover:text-[var(--text)]'}"
		>
			{$t('rest.rawResponse')}
		</button>
	</div>

	{#if tab === 'response'}
		<div
			class="flex min-h-11 shrink-0 flex-wrap items-center gap-x-4 gap-y-1 border-b border-[var(--border)] px-3 py-1.5"
		>
			<span class="text-xs font-semibold text-[var(--text-muted)]">
				{$t('rest.status')}:
				<span class="ml-1 text-sm font-bold text-[var(--text)]">
					{view.status ?? '—'}
				</span>
			</span>
			<span class="text-xs font-semibold text-[var(--text-muted)]">
				{$t('rest.size')}:
				<span class="ml-1 text-sm font-bold text-[var(--text)]">
					{formatRestSize(view.size)}
				</span>
			</span>
			<span class="text-xs font-semibold text-[var(--text-muted)]">
				{$t('rest.time')}:
				<span class="ml-1 text-sm font-bold text-[var(--text)]">
					{view.time === null ? '—' : formatRestTime(view.time)}
				</span>
			</span>

			{#if view.showSave}
				<label class="flex cursor-pointer select-none items-center gap-1.5 text-xs font-semibold text-[var(--text)]">
					<input
						type="checkbox"
						checked={saveResponse}
						onchange={(event) =>
							ontogglesave((event.currentTarget as HTMLInputElement).checked)}
						class="h-4 w-4 accent-[var(--accent)]"
					/>
					{$t('rest.save')}
				</label>
			{/if}

			<div class="ml-auto flex items-center gap-1">
				{#if view.canFormat}
					<button
						type="button"
						onclick={() => ontransform('format')}
						disabled={!view.hasText}
						class="flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-muted)] transition-all duration-150 hover:scale-110 hover:bg-white/5 hover:text-[var(--text)] active:scale-95 disabled:opacity-40"
						title={$t('common.format')}
						aria-label={$t('common.format')}
					>
						<Icon name="alignLeft" size={18} strokeWidth={1.9} />
					</button>
					<button
						type="button"
						onclick={() => ontransform('unescape')}
						disabled={!view.hasText}
						class="flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-muted)] transition-all duration-150 hover:scale-110 hover:bg-white/5 hover:text-[var(--text)] active:scale-95 disabled:opacity-40"
						title={$t('formatter.unescape')}
						aria-label={$t('formatter.unescape')}
					>
						<Icon name="eraser" size={18} strokeWidth={1.9} />
					</button>
				{/if}
				{#if view.canPreview}
					<button
						type="button"
						onclick={onpreview}
						class="flex h-8 w-8 items-center justify-center rounded-md transition-all duration-150 hover:scale-110 hover:bg-white/5 active:scale-95 {preview
							? 'text-[var(--accent)]'
							: 'text-[var(--text-muted)] hover:text-[var(--text)]'}"
						title={$t('rest.preview')}
						aria-label={$t('rest.preview')}
					>
						<Icon name="eye" size={18} strokeWidth={1.9} />
					</button>
				{/if}
				{#if view.isAttachment || view.isBinary}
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
					onclick={oncopy}
					disabled={!view.hasText}
					class="flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-muted)] transition-all duration-150 hover:scale-110 hover:bg-white/5 hover:text-[var(--text)] active:scale-95 disabled:opacity-40"
					title={$t('common.copy')}
					aria-label={$t('common.copy')}
				>
					<Icon name="copy" size={18} strokeWidth={1.9} />
				</button>
			</div>
		</div>

		<div class="min-h-0 flex-1">
			{#if view.isAttachment || view.isBinary}
				<div class="flex h-full flex-col items-center justify-center gap-3 px-6 text-center">
					<div
						class="flex h-14 w-14 items-center justify-center rounded-2xl bg-[var(--secondary-bg)] text-[var(--secondary-text)]"
					>
						<Icon name="file" size={26} />
					</div>
					<p class="text-sm font-bold text-[var(--text)]">
						{view.isAttachment ? $t('rest.attachment') : $t('rest.binary')}
					</p>
					<p class="max-w-sm text-xs text-[var(--text-muted)]">
						{view.isAttachment ? $t('rest.attachmentHint') : $t('rest.binaryHint')}
					</p>
					{#if view.attachmentName}
						<p class="max-w-full truncate text-xs font-semibold text-[var(--text)]">
							{view.attachmentName}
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
			{:else if !view.hasText}
				<div class="flex h-full items-center justify-center px-6 text-center">
					<p class="text-sm font-semibold text-[var(--text-muted)]">
						{$t('rest.noResponse')}
					</p>
				</div>
			{:else if preview && view.canPreview}
				<iframe
					title={$t('rest.preview')}
					sandbox=""
					referrerpolicy="no-referrer"
					srcdoc={view.text}
					class="h-full w-full border-0 bg-white"
				></iframe>
			{:else}
				<CodeMirrorEditor
					value={view.text}
					language={view.language ?? 'text'}
					{dark}
					readonly={true}
					ariaLabel={$t('rest.response')}
				/>
			{/if}
		</div>
	{:else if tab === 'headers'}
		<div class="min-h-0 flex-1 overflow-y-auto">
			{#if view.headers.length === 0}
				<p class="px-4 py-6 text-center text-xs font-semibold text-[var(--text-muted)]">
					{$t('rest.noResponseHeaders')}
				</p>
			{:else}
				<table class="w-full table-fixed text-left text-sm">
					<thead class="sticky top-0 bg-[var(--panel-bg)]">
						<tr class="border-b border-[var(--border)]">
							<th class="w-1/2 px-3 py-2 text-xs font-semibold text-[var(--text-muted)]">
								{$t('rest.headerName')}
							</th>
							<th class="w-1/2 px-3 py-2 text-xs font-semibold text-[var(--text-muted)]">
								{$t('rest.headerValue')}
							</th>
						</tr>
					</thead>
					<tbody>
						{#each view.headers as header, index (index)}
							<tr class="border-b border-[var(--border)]">
								<td class="break-words px-3 py-2 align-top font-semibold text-[var(--text)]">
									{header.name}
								</td>
								<td class="break-all px-3 py-2 align-top text-[var(--text)]">
									{header.value}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			{/if}
		</div>
	{:else}
		<div class="flex min-h-0 flex-1 flex-col">
			<div class="flex shrink-0 items-center gap-2 px-3 py-2">
				<span class="text-xs font-semibold text-[var(--text-muted)]">
					{$t('rest.status')}:
					<span class="ml-1 text-sm font-bold text-[var(--text)]">
						{view.status ?? '—'}
					</span>
				</span>
				<span class="text-xs font-semibold text-[var(--text-muted)]">
					{$t('rest.size')}:
					<span class="ml-1 text-sm font-bold text-[var(--text)]">
						{formatRestSize(view.size)}
					</span>
				</span>
				<button
					type="button"
					onclick={oncopyraw}
					disabled={!view.raw}
					class="ml-auto flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-muted)] transition-all duration-150 hover:scale-110 hover:bg-white/5 hover:text-[var(--text)] active:scale-95 disabled:opacity-40"
					title={$t('common.copy')}
					aria-label={$t('common.copy')}
				>
					<Icon name="copy" size={18} strokeWidth={1.9} />
				</button>
			</div>
			<div class="min-h-0 flex-1">
				<CodeMirrorEditor
					value={view.raw}
					language="text"
					{dark}
					readonly={true}
					ariaLabel={$t('rest.rawResponseHint')}
				/>
			</div>
		</div>
	{/if}
</section>
