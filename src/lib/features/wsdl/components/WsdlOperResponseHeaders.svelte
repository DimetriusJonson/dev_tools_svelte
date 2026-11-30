<script lang="ts">
	import { t } from '$lib/stores/i18n';
	import type { RestProperty } from '$lib/utils/http/types';

	let {
		headers = []
	}: {
		headers?: RestProperty[];
	} = $props();
</script>

<div class="min-h-0 flex-1 overflow-y-auto">
	{#if headers.length === 0}
		<p class="px-4 py-6 text-center text-xs font-semibold text-[var(--text-muted)]">
			{$t('rest.noResponseHeaders')}
		</p>
	{:else}
		<table class="w-full table-fixed text-left text-sm">
			<thead class="sticky top-0 bg-[var(--panel-bg)]">
				<tr class="border-b border-[var(--border)]">
					<th class="w-1/2 px-3 py-2 text-xs font-semibold text-[var(--text-muted)]">
						{$t('rest.headerName')}
					</th>
					<th class="w-1/2 px-3 py-2 text-xs font-semibold text-[var(--text-muted)]">
						{$t('rest.headerValue')}
					</th>
				</tr>
			</thead>
			<tbody>
				{#each headers as header, index (index)}
					<tr class="border-b border-[var(--border)]">
						<td class="break-words px-3 py-2 align-top font-semibold text-[var(--text)]">
							{header.name}
						</td>
						<td class="break-all px-3 py-2 align-top text-[var(--text)]">
							{header.value}
						</td>
					</tr>
				{/each}
			</tbody>
		</table>
	{/if}
</div>
