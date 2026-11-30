<script lang="ts">
	import Icon from '$lib/components/Icon.svelte';
	import { t } from '$lib/stores/i18n';
	import type { RestResponse } from '$lib/services/rest';
	import { detectLanguageFromHeaders } from '$lib/utils/http/content-type';
	import {
		filenameFromDisposition,
		getHeader,
		isAttachmentDisposition
	} from '$lib/utils/http/headers';
	import { byteLength } from '$lib/utils/http/raw-dump';
	import type { RestProperty } from '$lib/utils/http/types';
	import { RESPONSE_TABS, TAB_LABELS, type ResponseTab } from '../constants';
	import WsdlOperResponseBody from './WsdlOperResponseBody.svelte';
	import WsdlOperResponseHeaders from './WsdlOperResponseHeaders.svelte';
	import WsdlOperResponseRaw from './WsdlOperResponseRaw.svelte';

	let {
		response = null,
		savedBody = '',
		savedHeaders = [],
		savedStatusLine = '',
		tab = 'xml',
		ontab,
		saveResponse = false,
		ontogglesave,
		downloading = false,
		ondownload
	}: {
		/** The live answer, or `null` when the last one is only what SQLite kept. */
		response?: RestResponse | null;
		savedBody?: string;
		savedHeaders?: RestProperty[];
		savedStatusLine?: string;
		tab?: ResponseTab;
		ontab: (tab: ResponseTab) => void;
		saveResponse?: boolean;
		ontogglesave: (checked: boolean) => void;
		downloading?: boolean;
		ondownload: () => void;
	} = $props();

	/** The payload the tabs read: the live answer, or the one stored for this operation. */
	const body = $derived(response ? response.body : savedBody);
	const headers = $derived(response?.headers ?? savedHeaders);
	/** The first line of the exchange; a stored answer from an older database has none. */
	const statusLine = $derived(response?.status_line ?? savedStatusLine ?? '');
	const language = $derived(
		response?.language ?? detectLanguageFromHeaders(savedHeaders, savedBody)
	);
	const contentType = $derived(response?.content_type ?? getHeader(headers, 'content-type'));
	const attachmentHeader = $derived(getHeader(headers, 'content-disposition'));
	const attachmentName = $derived(response?.filename ?? filenameFromDisposition(attachmentHeader));
	const isAttachment = $derived(
		Boolean(response?.is_attachment) || isAttachmentDisposition(attachmentHeader)
	);
	const isBinary = $derived(
		Boolean(response?.is_binary) || (!language && contentType.length > 0 && !isAttachment)
	);
	const status = $derived(response?.status ?? null);
	const size = $derived(response ? response.size : savedBody ? byteLength(savedBody) : 0);
	const time = $derived(response?.duration_ms ?? null);
	const canFormat = $derived(language === 'json' || language === 'xml');
	// A binary answer is only savable as a file; a SOAP fault with a body is text.
	const showSaveCheckbox = $derived(!isAttachment && !isBinary);
</script>

<div
	class="flex min-h-0 min-w-0 flex-col overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--panel-bg)] shadow-[var(--shadow)]"
>
	<div class="flex h-11 shrink-0 items-center gap-1 border-b border-[var(--border)] px-2">
		<span class="mr-1 text-sm font-bold text-[var(--text)]">{$t('wsdl.response')}</span>
		{#each RESPONSE_TABS as item (item)}
			<button
				type="button"
				onclick={() => ontab(item)}
				class="rounded-md px-3 py-1.5 text-sm font-bold transition-colors duration-150 {tab ===
				item
					? 'bg-[var(--panel-bg-alt)] text-[var(--text)]'
					: 'text-[var(--text-muted)] hover:text-[var(--text)]'}"
			>
				{$t(TAB_LABELS[item])}
			</button>
		{/each}
	</div>

	{#if tab === 'xml'}
		<WsdlOperResponseBody
			{status}
			{size}
			{time}
			{language}
			{body}
			{isAttachment}
			{isBinary}
			attachmentName={attachmentName ?? ''}
			{canFormat}
			{showSaveCheckbox}
			{saveResponse}
			{ontogglesave}
			{downloading}
			{ondownload}
		/>
	{:else if tab === 'headers'}
		<WsdlOperResponseHeaders {headers} />
	{:else}
		<WsdlOperResponseRaw statusLine={statusLine ?? ''} {headers} {body} {language} />
	{/if}
</div>
