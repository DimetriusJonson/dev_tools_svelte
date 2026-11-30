<script lang="ts">
	import CodeMirrorEditor from '$lib/components/CodeMirrorEditor.svelte';
	import { t } from '$lib/stores/i18n';
	import { isDark } from '$lib/stores/theme';

	let {
		value = '',
		onchange
	}: {
		value?: string;
		onchange: (value: string) => void;
	} = $props();

	const dark = $derived($isDark);
</script>

<CodeMirrorEditor
	value={value}
	language="xml"
	{dark}
	placeholder={$t('rest.bodyPlaceholder')}
	ariaLabel={$t('wsdl.request')}
	{onchange}
/>
