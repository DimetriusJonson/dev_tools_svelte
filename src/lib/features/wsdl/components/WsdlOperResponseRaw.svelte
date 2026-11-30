<script lang="ts">
	import CodeMirrorEditor from '$lib/components/CodeMirrorEditor.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import { t } from '$lib/stores/i18n';
	import { isDark } from '$lib/stores/theme';
	import { notify } from '$lib/stores/toast';
	import { copyText } from '$lib/utils/clipboard';
	import { buildRawResponse } from '$lib/utils/http/raw-dump';
	import { formatRawResponseDump } from '$lib/utils/wsdl';
	import type { RestProperty } from '$lib/utils/http/types';

	let {
		statusLine = '',
		headers = [],
		body = '',
		language = null
	}: {
		/** The first line of the exchange; a stored answer from an older database has none. */
		statusLine?: string;
		headers?: RestProperty[];
		/** The payload as received — never the formatted mirror of the `XML` tab. */
		body?: string;
		language?: 'json' | 'xml' | 'html' | 'text' | null;
	} = $props();

	const dark = $derived($isDark);

	// The whole exchange: the status line the server answered with, one header per line,
	// the blank line that separates them, and the body exactly as it arrived.
	const dump = $derived(buildRawResponse(statusLine, headers, body));

	// A mirror of the dump: `Format` rewrites only what this tab shows, so neither the
	// stored bytes nor the `XML` tab's own mirror change.
	let text = $state('');
	$effect(() => {
		text = dump;
	});

	/**
	 * A markup answer stays markup inside the dump, so the tab highlights it as XML and
	 * offers `Format`; anything else is plain text with no format action.
	 */
	const editorLanguage = $derived(language === 'xml' ? 'xml' : 'text');
	const canFormat = $derived(language === 'xml' && body.length > 0);

	/**
	 * `Format` on the `Raw` tab re-indents only the payload. The status line and the
	 * header block above it stay exactly as they arrived, and the stored bytes are
	 * not touched — this rewrites the tab's mirror alone.
	 */
	function formatRawResponse(): void {
		try {
			text = formatRawResponseDump(statusLine, headers, body);
		} catch {
			notify($t('formatter.invalid'), 'error');
		}
	}

	async function copyRawResponse(): Promise<void> {
		if (text) await copyText(text);
	}
</script>

<div class="flex min-h-0 flex-1 flex-col">
	<div class="flex shrink-0 items-center gap-2 px-3 py-2">
		{#if canFormat}
			<button
				type="button"
				onclick={formatRawResponse}
				class="flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-muted)] transition-all duration-150 hover:scale-110 hover:bg-white/5 hover:text-[var(--text)] active:scale-95"
				title={$t('common.format')}
				aria-label={$t('common.format')}
			>
				<Icon name="alignLeft" size={18} strokeWidth={1.9} />
			</button>
		{/if}
		<button
			type="button"
			onclick={() => void copyRawResponse()}
			disabled={!text}
			class="flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-muted)] transition-all duration-150 hover:scale-110 hover:bg-white/5 hover:text-[var(--text)] active:scale-95 disabled:opacity-40"
			title={$t('common.copy')}
			aria-label={$t('common.copy')}
		>
			<Icon name="copy" size={18} strokeWidth={1.9} />
		</button>
	</div>
	<div class="min-h-0 flex-1">
		<CodeMirrorEditor
			value={text}
			language={editorLanguage}
			{dark}
			readonly={true}
			ariaLabel={$t('wsdl.tabRaw')}
		/>
	</div>
</div>
