<script lang="ts">
	import CodeMirrorEditor from '$lib/components/CodeMirrorEditor.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import PropertyEditor from '$lib/components/PropertyEditor.svelte';
	import PropertyFilesEditor from '$lib/components/PropertyFilesEditor.svelte';
	import { t } from '$lib/stores/i18n';
	import { isDark } from '$lib/stores/theme';
	import { notify } from '$lib/stores/toast';
	import { formatContent } from '$lib/utils/formatters';
	import { MULTIPART_TABS } from '$lib/utils/http/types';
	import {
		validateFileRow,
		validateFileRows,
		validateProperties
	} from '$lib/utils/validation/rules';
	import { propertyFieldHint, validationMessage } from '$lib/utils/validation';
	import { BODY_TYPES } from '../constants';
	import type { BodyType, MultipartTab } from '$lib/services/rest';
	import type { RestFileRow, RestProperty, ValidationIssue } from '$lib/utils/http/types';

	let {
		bodyType = 'json',
		body = '',
		form = [],
		multipart = [],
		files = [],
		multipartTab = 'fields',
		onbodytype,
		onbody,
		onform,
		onmultipartfields,
		onfiles,
		onmultiparttab
	}: {
		bodyType?: BodyType;
		body?: string;
		form?: RestProperty[];
		multipart?: RestProperty[];
		files?: RestFileRow[];
		multipartTab?: MultipartTab;
		onbodytype: (type: BodyType) => void;
		onbody: (body: string) => void;
		onform: (rows: RestProperty[]) => void;
		onmultipartfields: (rows: RestProperty[]) => void;
		onfiles: (rows: RestFileRow[]) => void;
		onmultiparttab: (tab: MultipartTab) => void;
	} = $props();

	const dark = $derived($isDark);

	const formIssues = $derived(
		bodyType === 'form' ? validateProperties('form', form) : []
	);
	const multipartFieldIssues = $derived(
		bodyType === 'multipart' ? validateProperties('multipart', multipart) : []
	);
	const multipartFileIssues = $derived(
		bodyType === 'multipart' ? validateFileRows(files) : []
	);
	// The Form tab is a container for two tables, so it is marked when either one fails.
	const multipartIssues = $derived([...multipartFieldIssues, ...multipartFileIssues]);
	// Which issues a body tab reports; tabs with no table never have any.
	const bodyIssues = $derived<Record<BodyType, ValidationIssue[]>>({
		json: [],
		xml: [],
		text: [],
		form: formIssues,
		multipart: multipartIssues
	});

	/** Cell-level hints for PropertyEditor: a localized reason, or `null` when valid. */
	function hintFor(kind: 'form' | 'multipart') {
		return (field: 'name' | 'value', row: RestProperty, index: number): string | null =>
			propertyFieldHint(kind, field, row, index, $t);
	}

	/**
	 * Cell-level hints for the file table. `value` is the file cell: a row that kept a
	 * filename after a reload has no bytes left, and that is what this explains.
	 */
	function fileHint(field: 'name' | 'value', row: RestFileRow, index: number): string | null {
		const issue = validateFileRow(row, index).find((item) => item.field === field);
		return issue ? validationMessage(issue, $t) : null;
	}

	function formatBody(): void {
		if (bodyType !== 'json' && bodyType !== 'xml') return;
		try {
			onbody(
				formatContent(bodyType, body, {
					indent: 4,
					doFormat: true,
					doUnescape: false
				})
			);
		} catch {
			notify($t('formatter.invalid'), 'error');
		}
	}
</script>

<section class="flex min-h-0 flex-1 flex-col overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--panel-bg)] shadow-[var(--shadow)]">
	<div class="flex h-11 shrink-0 items-center gap-1 border-b border-[var(--border)] px-2">
		{#each BODY_TYPES as type (type)}
			<button
				type="button"
				onclick={() => onbodytype(type)}
				class="flex items-center gap-1 rounded-md px-3 py-1.5 text-sm font-bold transition-colors duration-150 {bodyType ===
				type
					? 'bg-[var(--panel-bg-alt)] text-[var(--text)]'
					: 'text-[var(--text-muted)] hover:text-[var(--text)]'}"
			>
				{$t(`rest.body.${type}`)}
				{#if bodyIssues[type].length}
					<span
						class="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--danger)]"
						title={validationMessage(bodyIssues[type][0], $t)}
					></span>
				{/if}
			</button>
		{/each}
		{#if bodyType === 'json' || bodyType === 'xml'}
			<button
				type="button"
				onclick={formatBody}
				class="ml-auto flex h-8 w-8 items-center justify-center rounded-md text-[var(--text-muted)] transition-all duration-150 hover:scale-110 hover:bg-white/5 hover:text-[var(--text)] active:scale-95"
				title={$t('common.format')}
				aria-label={$t('common.format')}
			>
				<Icon
					name={bodyType === 'json' ? 'braces' : 'alignLeft'}
					size={18}
					strokeWidth={1.9}
				/>
			</button>
		{/if}
	</div>
	<div class="min-h-0 flex-1 overflow-hidden">
		{#if bodyType === 'form'}
			<div class="h-full p-2">
				<PropertyEditor
					rows={form}
					onchange={onform}
					fieldHint={hintFor('form')}
					nameLabel={$t('rest.paramName')}
					valueLabel={$t('rest.paramValue')}
					namePlaceholder={$t('rest.paramName')}
					valuePlaceholder={$t('rest.paramValue')}
					addLabel={$t('rest.addProperty')}
					removeLabel={$t('rest.removeProperty')}
				/>
			</div>
		{:else if bodyType === 'multipart'}
			<div class="flex h-full flex-col">
				<div class="flex shrink-0 items-center gap-1 px-2 pt-2">
					{#each MULTIPART_TABS as tab (tab)}
						<button
							type="button"
							onclick={() => onmultiparttab(tab)}
							class="flex items-center gap-1 rounded-md px-3 py-1 text-sm font-bold transition-colors duration-150 {multipartTab ===
							tab
								? 'bg-[var(--row-active)] text-[var(--text)]'
								: 'text-[var(--text-muted)] hover:text-[var(--text)]'}"
						>
							{$t(`rest.multipart.${tab}`)}
							{#if tab === 'fields' && multipartFieldIssues.length}
								<span
									class="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--danger)]"
									title={validationMessage(multipartFieldIssues[0], $t)}
								></span>
							{:else if tab === 'files' && multipartFileIssues.length}
								<span
									class="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--danger)]"
									title={validationMessage(multipartFileIssues[0], $t)}
								></span>
							{/if}
						</button>
					{/each}
				</div>
				<div class="min-h-0 flex-1 p-2">
					{#if multipartTab === 'fields'}
						<PropertyEditor
							rows={multipart}
							onchange={onmultipartfields}
							fieldHint={hintFor('multipart')}
							nameLabel={$t('rest.multipart.fieldName')}
							valueLabel={$t('rest.multipart.fieldValue')}
							namePlaceholder={$t('rest.multipart.fieldName')}
							valuePlaceholder={$t('rest.multipart.fieldValue')}
							addLabel={$t('rest.addProperty')}
							removeLabel={$t('rest.removeProperty')}
						/>
					{:else}
						<PropertyFilesEditor
							rows={files}
							onchange={onfiles}
							fieldHint={fileHint}
							nameLabel={$t('rest.multipart.partName')}
							fileLabel={$t('rest.multipart.file')}
							namePlaceholder={$t('rest.multipart.partName')}
							filePlaceholder={$t('rest.multipart.noFile')}
							addLabel={$t('rest.multipart.addFile')}
							removeLabel={$t('rest.multipart.removeFile')}
							pickLabel={$t('rest.multipart.pickFile')}
							pickTitle={$t('rest.multipart.pickTitle')}
						/>
					{/if}
				</div>
			</div>
		{:else}
			<CodeMirrorEditor
				value={body}
				language={bodyType === 'json' ? 'json' : bodyType === 'xml' ? 'xml' : 'text'}
				{dark}
				placeholder={$t('rest.bodyPlaceholder')}
				ariaLabel={$t('rest.body')}
				onchange={(next) => onbody(next)}
			/>
		{/if}
	</div>
</section>
