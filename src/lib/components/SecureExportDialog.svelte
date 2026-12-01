<script lang="ts">
	import { t } from '$lib/stores/i18n';
	import ModalDialog from './ModalDialog.svelte';

	let {
		onreplace,
		onkeep,
		oncancel
	}: {
		/** Copy the command with the revealed secrets. */
		onreplace: () => void;
		/** Copy it with `{{ name }}` left as text. */
		onkeep: () => void;
		/** Copy nothing. */
		oncancel: () => void;
	} = $props();
</script>

<ModalDialog
	heading={$t('vars.secureWarning')}
	headingId="secure-export-heading"
	width="w-[460px]"
	actions={[
		{ label: $t('vars.replace'), onclick: onreplace, primary: true },
		{ label: $t('vars.keepTemplates'), onclick: onkeep, primary: true },
		{ label: $t('common.cancel'), onclick: oncancel }
	]}
/>
