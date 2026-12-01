<script lang="ts">
	import ModalDialog from '$lib/components/ModalDialog.svelte';
	import { t } from '$lib/stores/i18n';

	let {
		onyes,
		onno,
		oncancel
	}: {
		/** Re-import and rewrite every body that was edited. */
		onyes: () => void;
		/** Re-import and keep the edited bodies. */
		onno: () => void;
		/** Fetch nothing and write nothing. */
		oncancel: () => void;
	} = $props();
</script>

<ModalDialog
	heading={$t('wsdl.refreshOverwrite')}
	headingId="wsdl-refresh-overwrite-heading"
	actions={[
		{ label: $t('wsdl.resetConfirmYes'), onclick: onyes, primary: true },
		{ label: $t('wsdl.resetConfirmNo'), onclick: onno },
		{ label: $t('common.cancel'), onclick: oncancel }
	]}
/>
