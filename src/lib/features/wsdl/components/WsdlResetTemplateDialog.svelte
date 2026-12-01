<script lang="ts">
	import ModalDialog from '$lib/components/ModalDialog.svelte';
	import { t } from '$lib/stores/i18n';

	let {
		onyes,
		onno
	}: {
		/** Replace the edited body with the generated template. */
		onyes: () => void;
		/** Keep the body as it is. */
		onno: () => void;
	} = $props();
</script>

<ModalDialog
	heading={$t('wsdl.resetConfirm')}
	headingId="wsdl-reset-confirm-heading"
	actions={[
		{ label: $t('wsdl.resetConfirmYes'), onclick: onyes, primary: true },
		{ label: $t('wsdl.resetConfirmNo'), onclick: onno }
	]}
/>
