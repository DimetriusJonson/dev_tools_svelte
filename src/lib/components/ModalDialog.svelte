<script lang="ts">
	import Icon from './Icon.svelte';

	/** One answer of the dialog: the affirmative one is the accent pill, the rest are quiet. */
	export interface DialogAction {
		label: string;
		onclick: () => void;
		primary?: boolean;
	}

	let {
		heading,
		headingId,
		actions,
		width = 'w-[420px]'
	}: {
		/** The question the dialog asks; it is the dialog's accessible name. */
		heading: string;
		/** Element id of the heading, referenced by `aria-labelledby`. */
		headingId: string;
		actions: DialogAction[];
		/** Panel width class; the wide variant is for a heading that wraps. */
		width?: string;
	} = $props();

	const primaryClass =
		'rounded-full bg-[var(--accent)] px-4 py-1.5 text-xs font-bold text-[var(--accent-text)] transition-all duration-150 hover:scale-105 hover:bg-[var(--accent-hover)] active:scale-95';
	const quietClass =
		'rounded-full px-4 py-1.5 text-xs font-bold text-[var(--text-muted)] transition-all duration-150 hover:scale-105 hover:bg-[var(--panel-bg-alt)] active:scale-95';
</script>

<div
	class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
	role="dialog"
	aria-modal="true"
	aria-labelledby={headingId}
>
	<div
		class="{width} max-w-full rounded-xl border border-[var(--border-strong)] bg-[var(--panel-bg)] p-4 shadow-2xl"
	>
		<div class="flex items-start gap-3">
			<Icon
				name="warning"
				size={20}
				strokeWidth={1.9}
				class="mt-0.5 shrink-0 text-[var(--danger-text)]"
			/>
			<p id={headingId} class="text-sm leading-relaxed text-[var(--text)]">{heading}</p>
		</div>
		<div class="mt-4 flex flex-wrap items-center gap-2">
			{#each actions as action (action.label)}
				<button
					type="button"
					onclick={action.onclick}
					class={action.primary ? primaryClass : quietClass}
				>
					{action.label}
				</button>
			{/each}
		</div>
	</div>
</div>
