import { get } from 'svelte/store';
import { t } from '$lib/stores/i18n';
import type { RequestValidationSource } from '$lib/utils/http/types';
import { blockedMessage } from '$lib/utils/validation';
import { validateRequest } from '$lib/utils/validation/rules';

/**
 * Message that explains why a request cannot be sent, or `null` when it is valid.
 * Send, cURL copy and download all read this one gate, so a request that cannot go
 * on the wire is never exported either.
 */
export function validationFailure(request: RequestValidationSource): string | null {
	return blockedMessage(validateRequest(request), get(t));
}
