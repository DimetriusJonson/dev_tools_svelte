<script lang="ts">
	import Icon from '$lib/components/Icon.svelte';
	import { t } from '$lib/stores/i18n';
	import type { WsdlEndpoint } from '$lib/services/wsdl';
	import type { SoapVersion } from '$lib/utils/wsdl';

	let {
		name = '',
		serviceName = '',
		soapVersion = 'soap11',
		endpoints = [],
		endpointId = '',
		running = false,
		onendpoint,
		onexecute
	}: {
		name?: string;
		serviceName?: string;
		soapVersion?: SoapVersion;
		endpoints?: WsdlEndpoint[];
		endpointId?: string;
		running?: boolean;
		onendpoint: (endpointId: string) => void;
		onexecute: () => void;
	} = $props();

	// A file can bind the same operation through two ports, so the address in the tooltip
	// is the one the user picked, not the first row the file declares.
	const endpoint = $derived(endpoints.find((item) => item.id === endpointId) ?? null);
</script>

<div class="flex h-12 shrink-0 items-center gap-2">
	<div class="flex min-w-[96px] max-w-[220px] shrink flex-col justify-center">
		<p class="truncate text-sm font-bold text-[var(--text)]">{name}</p>
		<p class="truncate text-[11px] font-semibold text-[var(--text-muted)]">
			{serviceName} · SOAP {soapVersion === 'soap12' ? '1.2' : '1.1'}
		</p>
	</div>

	<div class="relative min-w-0 flex-1">
		<select
			value={endpointId}
			onchange={(event) => onendpoint((event.currentTarget as HTMLSelectElement).value)}
			disabled={endpoints.length === 0}
			class="h-10 w-full appearance-none rounded-lg border border-[var(--border-strong)] bg-[var(--panel-bg)] px-3 pr-9 text-xs font-semibold text-[var(--text)] outline-none transition-colors duration-150 hover:border-[var(--accent)] focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-50"
			aria-label={$t('wsdl.endpoint')}
			title={endpoint?.url ?? $t('wsdl.noEndpoint')}
		>
			{#if endpoints.length === 0}
				<option value="">{$t('wsdl.noEndpoint')}</option>
			{/if}
			{#each endpoints as item (item.id)}
				<option value={item.id}>{item.url}</option>
			{/each}
		</select>
		<Icon
			name="chevronDown"
			size={16}
			class="pointer-events-none absolute right-3 top-1/2 -translate-y-1/2 text-[var(--text-muted)]"
		/>
	</div>

	<button
		type="button"
		onclick={onexecute}
		class="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-[var(--accent)] text-[var(--accent-text)] transition-all duration-150 hover:scale-105 active:scale-95"
		title={running ? $t('wsdl.abort') : $t('wsdl.execute')}
		aria-label={running ? $t('wsdl.abort') : $t('wsdl.execute')}
		aria-busy={running}
	>
		<Icon name="globe" size={20} class={running ? 'animate-spin' : ''} />
	</button>
</div>
