import type { BodyType } from '$lib/services/rest';

/** The method list of the request method `<select>`. */
export const METHODS = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS'] as const;

/** The body tabs in the order they appear on the request panel. */
export const BODY_TYPES: BodyType[] = ['json', 'xml', 'text', 'form', 'multipart'];
