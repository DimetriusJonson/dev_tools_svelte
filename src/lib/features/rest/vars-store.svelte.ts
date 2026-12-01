import { listGlobalVars, revealGlobalVar } from '$lib/services/vars';
import { get } from 'svelte/store';
import { t } from '$lib/stores/i18n';
import { notify } from '$lib/stores/toast';
import { multipartBoundary } from '$lib/utils/http/content-type';
import type { RestRequest, RestResponse } from '$lib/services/rest';
import { dumpPreview, withValues } from './request-dump';
import {
	describeVarError,
	maskedValues,
	referencedVarNames,
	varValues,
	type VarValues
} from '$lib/utils/vars';
import { isTauriRuntime } from '$lib/utils/runtime';

/**
 * The global variables this page can substitute, plus the read-only Raw dump they
 * feed. Plain values come from the list; a safe value is read only when the user chose
 * "Replace" in the export dialog, so nothing secret is fetched for the Raw tab.
 */
export function createVarsStore(source: {
	active: () => RestRequest | null;
	response: () => RestResponse | null;
}) {
	let vars = $state<VarValues>({});
	// Raw request preview needs a boundary that does not change on every keystroke.
	// The request itself always gets a fresh one from the encoder, so this marker is
	// only the layout hint shown before a run.
	const previewBoundary = multipartBoundary();

	/** What the Raw tab shows before a run: plain values, safe ones as the mask. */
	const dumpSource = $derived(
		source.active() ? withValues(source.active() as RestRequest, maskedValues(vars)) : null
	);

	const rawRequestText = $derived(
		source.response()?.raw_request ??
			source.active()?.raw_request ??
			(dumpSource ? dumpPreview(dumpSource, previewBoundary) : '')
	);

	// `{{ name }}` is expanded by the desktop backend, which is the only place that can
	// read the stored values. The browser build can only send the template verbatim.
	const templateNames = $derived(
		source.active() ? referencedVarNames(source.active() as RestRequest) : []
	);
	const hasTemplates = $derived(templateNames.length > 0);
	const templatesNeedDesktop = $derived(hasTemplates && !isTauriRuntime());

	/** Reloads the variable list so a dump or an export never works from stale values. */
	async function refresh(): Promise<void> {
		if (!isTauriRuntime()) return;
		try {
			vars = varValues(await listGlobalVars());
		} catch (error) {
			notify(describeVarError(error, get(t)) || get(t)('vars.loadFailed'), 'error');
		}
	}

	/**
	 * Reads the values behind the safe templates of a request. They live in this page's
	 * memory for the duration of one copy and never reach SQLite or localStorage.
	 */
	async function revealSecure(request: RestRequest): Promise<VarValues> {
		const values: VarValues = { ...vars };
		for (const name of referencedVarNames(request)) {
			const entry = values[name];
			if (!entry?.secure) continue;
			const secret = await revealGlobalVar(entry.id);
			values[name] = { ...entry, value: secret };
		}
		return values;
	}

	return {
		get vars() {
			return vars;
		},
		get rawRequestText() {
			return rawRequestText;
		},
		get hasTemplates() {
			return hasTemplates;
		},
		get templatesNeedDesktop() {
			return templatesNeedDesktop;
		},
		refresh,
		revealSecure
	};
}
