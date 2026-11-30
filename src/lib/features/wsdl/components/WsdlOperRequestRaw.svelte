<script lang="ts">
	import CodeMirrorEditor from '$lib/components/CodeMirrorEditor.svelte';
	import { t } from '$lib/stores/i18n';
	import { isDark } from '$lib/stores/theme';

	let {
		text = '',
		hasTemplates = false
	}: {
		text?: string;
		/** The request mentions `{{ name }}`, so the tab explains what it shows. */
		hasTemplates?: boolean;
	} = $props();

	const dark = $derived($isDark);

	/**
	 * The payload of this dump is always the SOAP envelope, so the tab reads it as XML: the
	 * markup inside is highlighted while the request line and the header block above it stay
	 * plain text content, exactly like the response `Raw` tab does for a markup answer.
	 * An empty dump has nothing to highlight.
	 */
	const language = $derived(text.includes('<') ? 'xml' : 'text');
</script>

<!-- The tab body container is a block, not a flex column, so this branch
	fills it with `h-full`: `flex-1` here would leave the editor unbounded
	and the dump would have no vertical scrollbar. -->
<div class="flex h-full min-h-0 flex-col gap-1">
	{#if hasTemplates}
		<p class="shrink-0 px-2 text-xs leading-relaxed text-[var(--text-muted)]">
			{$t('vars.rawHint')}
		</p>
	{/if}
	<div class="min-h-0 flex-1">
		<CodeMirrorEditor
			value={text}
			language={language}
			{dark}
			readonly={true}
			ariaLabel={$t('wsdl.tabRaw')}
		/>
	</div>
</div>
