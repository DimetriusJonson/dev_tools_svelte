<script lang="ts">
	import Icon from '$lib/components/Icon.svelte';
	import { t } from '$lib/stores/i18n';
	import { validateQueryUrl } from '$lib/utils/validation/rules';
	import { validationMessage } from '$lib/utils/validation';
	import { METHODS } from '../constants';

	let {
		method = 'GET',
		url = '',
		disabled = false,
		running = false,
		onmethod,
		onurl,
		onexecute
	}: {
		method?: string;
		url?: string;
		disabled?: boolean;
		running?: boolean;
		onmethod: (method: string) => void;
		onurl: (url: string) => void;
		onexecute: () => void;
	} = $props();

	const queryIssues = $derived(validateQueryUrl(url));
	const urlClass = $derived(
		'h-11 min-w-0 flex-1 rounded-lg border bg-[var(--panel-bg)] px-3 font-mono text-sm text-[var(--text)] outline-none transition-colors duration-150 placeholder:text-[var(--text-muted)] disabled:opacity-50 ' +
			(queryIssues.length
				? 'border-[var(--danger)] focus-visible:ring-2 focus-visible:ring-[var(--danger)]'
				: 'border-[var(--border-strong)] hover:border-[var(--accent)] focus-visible:ring-2 focus-visible:ring-[var(--accent)]')
	);
</script>

<div class="flex h-14 shrink-0 items-center gap-2 pb-2">
	<div class="relative w-[120px] shrink-0">
		<select
			value={method}
			onchange={(event) => onmethod((event.currentTarget as HTMLSelectElement).value)}
			disabled={disabled}
			class="h-11 w-full appearance-none rounded-lg border border-[var(--border-strong)] bg-[var(--panel-bg)] px-3 pr-8 text-sm font-bold text-[var(--text)] outline-none transition-colors duration-150 hover:border-[var(--accent)] focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:opacity-50"
			aria-label={$t('rest.method')}
		>
			{#each METHODS as method (method)}
				<option value={method}>{method}</option>
			{/each}
		</select>
		<Icon
			name="chevronDown"
			size={15}
			class="pointer-events-none absolute right-2.5 top-1/2 -translate-y-1/2 text-[var(--text-muted)]"
		/>
	</div>

	<input
		value={url}
		oninput={(event) => onurl((event.currentTarget as HTMLInputElement).value)}
		disabled={disabled}
		placeholder={$t('rest.urlPlaceholder')}
		spellcheck="false"
		autocapitalize="off"
		autocorrect="off"
		class={urlClass}
		aria-label={$t('rest.url')}
		aria-invalid={queryIssues.length > 0}
		title={queryIssues.length ? validationMessage(queryIssues[0], $t) : undefined}
	/>

	<button
		type="button"
		onclick={onexecute}
		disabled={disabled}
		class="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-[var(--accent)] text-[var(--accent-text)] transition-all duration-150 hover:scale-105 hover:bg-[var(--accent-hover)] active:scale-95 disabled:opacity-50 {running
			? 'ring-2 ring-red-400 ring-offset-2 ring-offset-[var(--app-bg)]'
			: ''}"
		title={running ? $t('rest.abort') : $t('rest.execute')}
		aria-label={running ? $t('rest.abort') : $t('rest.execute')}
	>
		<Icon name="globe" size={22} strokeWidth={2.1} class={running ? 'animate-spin' : ''} />
	</button>
</div>
