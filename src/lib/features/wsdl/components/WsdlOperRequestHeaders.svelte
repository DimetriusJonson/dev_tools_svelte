<script lang="ts">
	import PropertyEditor from '$lib/components/PropertyEditor.svelte';
	import { t } from '$lib/stores/i18n';
	import type { RestProperty } from '$lib/utils/http/types';

	let {
		rows = [],
		onchange,
		fieldHint,
		isLocked,
		lockedTitle = ''
	}: {
		rows?: RestProperty[];
		onchange: (rows: RestProperty[]) => void;
		/** Localized reason a cell breaks the RFC, or `null` when it follows the standard. */
		fieldHint?: (field: 'name' | 'value', row: RestProperty, index: number) => string | null;
		/** A row the binding writes on its own: read-only and never validated. */
		isLocked?: (row: RestProperty) => boolean;
		lockedTitle?: string;
	} = $props();
</script>

<div class="h-full p-2">
	<PropertyEditor
		{rows}
		{onchange}
		{fieldHint}
		locked={isLocked}
		{lockedTitle}
		nameLabel={$t('rest.headerName')}
		valueLabel={$t('rest.headerValue')}
		namePlaceholder={$t('rest.headerName')}
		valuePlaceholder={$t('rest.headerValue')}
		addLabel={$t('rest.addProperty')}
		removeLabel={$t('rest.removeProperty')}
	/>
</div>
