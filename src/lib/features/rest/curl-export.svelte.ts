import { get } from 'svelte/store';
import { t } from '$lib/stores/i18n';
import { notify } from '$lib/stores/toast';
import { copyText } from '$lib/utils/clipboard';
import type { CurlShell } from '$lib/utils/http/types';
import type { RestRequest } from '$lib/services/rest';
import { isTauriRuntime } from '$lib/utils/runtime';
import {
	describeVarError,
	plainValues,
	referencedVarNames,
	requestHasTemplates,
	type VarValues
} from '$lib/utils/vars';
import { curlText, withValues } from './request-dump';
import { validationFailure } from './request-validation';

/** What the export needs from the variable store and the request list. */
interface CurlExportSource {
	requests: () => RestRequest[];
	active: () => RestRequest | null;
	vars: () => VarValues;
	refreshVars: () => Promise<void>;
	revealSecure: (request: RestRequest) => Promise<VarValues>;
}

/**
 * The cURL export of a request: the two shell flavors, the gate that keeps an invalid
 * request from being exported, and the question asked before a safe value is copied.
 */
export function createCurlExport(source: CurlExportSource) {
	let secureDialog = $state(false);
	// The export waiting for the answer, so the dialog's buttons know what to copy.
	let pendingExport: { request: RestRequest; shell: CurlShell } | null = null;

	/**
	 * Exports a request as cURL. Plain variables are always substituted; when the
	 * request also references a safe variable the user decides whether its real value
	 * goes into the clipboard or the template stays as text.
	 */
	async function exportCurl(request: RestRequest, shell: CurlShell): Promise<void> {
		if (!isTauriRuntime()) {
			// The browser build cannot read the variable store at all, so it would write
			// the template literally.
			if (requestHasTemplates(request)) {
				notify(get(t)('vars.curlUnavailable'), 'error');
				return;
			}
			await copyText(curlText(withValues(request, source.vars()), shell));
			return;
		}
		await source.refreshVars();
		if (!referencedVarNames(request).some((name) => source.vars()[name]?.secure)) {
			await copyText(curlText(withValues(request, source.vars()), shell));
			return;
		}
		pendingExport = { request, shell };
		secureDialog = true;
	}

	/** Answers the safe-variable question: "Replace" copies the real values. */
	async function resolveSecureExport(replace: boolean): Promise<void> {
		const target = pendingExport;
		pendingExport = null;
		secureDialog = false;
		if (!target) return;
		try {
			const values = replace
				? await source.revealSecure(target.request)
				: plainValues(source.vars());
			await copyText(curlText(withValues(target.request, values), target.shell));
		} catch (error) {
			notify(describeVarError(error, get(t)) || get(t)('vars.loadFailed'), 'error');
		}
	}

	async function copyCurl(id: string, shell: CurlShell): Promise<void> {
		const request = source.requests().find((item) => item.id === id);
		if (!request) return;
		const failure = validationFailure(request);
		if (failure) {
			notify(failure, 'error');
			return;
		}
		await exportCurl(request, shell);
	}

	async function copyRawCurl(shell: CurlShell): Promise<void> {
		const request = source.active();
		if (!request) return;
		const failure = validationFailure(request);
		if (failure) {
			notify(failure, 'error');
			return;
		}
		await exportCurl(request, shell);
	}

	/** Drops the pending command without touching the clipboard. */
	function cancelExport(): void {
		pendingExport = null;
		secureDialog = false;
	}

	return {
		get secureDialog() {
			return secureDialog;
		},
		resolveSecureExport,
		cancelExport,
		copyCurl,
		copyRawCurl
	};
}
