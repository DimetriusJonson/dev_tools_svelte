import { invokeCommand, isTauriRuntime } from './ipc';

/**
 * Every pane a resizer can drag is stored in one table (`layout_state`), keyed by the layout
 * it belongs to: a global row for a tool's own panes (`xml`, `url`, `rest-explorer`) and one
 * row per request or operation (`rest-request:<id>`, `wsdl-operation:<id>`), so a REST request
 * and a WSDL operation reopen at the sizes they were left at.
 */
export interface LayoutSize {
	width: number | null;
	height: number | null;
}

/** The smallest pane the pages allow. The backend clamps a stored size to it as well. */
export const MIN_PANE_PX = 160;

/** A layout that lives on its own: one tool's panes, shared by every request. */
export const XML_LAYOUT_KEY = 'xml';
export const JSON_LAYOUT_KEY = 'json';
export const URL_LAYOUT_KEY = 'url';
export const REST_EXPLORER_LAYOUT_KEY = 'rest-explorer';
export const WSDL_EXPLORER_LAYOUT_KEY = 'wsdl-explorer';

/** The row a request's own panes live under. The prefix is spelled the same in `layout.rs`. */
export function restRequestKey(id: string): string {
	return `rest-request:${id}`;
}

/** The row an operation's own panes live under. */
export function wsdlOperationKey(id: string): string {
	return `wsdl-operation:${id}`;
}

const LAYOUT_PREFIX = 'devtools.layout.';

function readLocal(key: string): LayoutSize | null {
	if (typeof window === 'undefined') return null;
	try {
		const raw = window.localStorage.getItem(LAYOUT_PREFIX + key);
		return raw ? (JSON.parse(raw) as LayoutSize) : null;
	} catch {
		return null;
	}
}

function writeLocal(key: string, value: LayoutSize): void {
	if (typeof window === 'undefined') return;
	try {
		window.localStorage.setItem(LAYOUT_PREFIX + key, JSON.stringify(value));
	} catch {
		/* storage can be unavailable in private mode */
	}
}

/** A row written while the window was wider can leave a pane below the app's own minimum. */
function clamp(size: number | null): number | null {
	return size === null ? null : Math.max(size, MIN_PANE_PX);
}

/**
 * A drag reads the pointer position through `getBoundingClientRect`, so a browser zoom or a
 * fractional device-pixel ratio hands back something like `678.6`. SQLite stores whole pixels,
 * so both directions round: a fractional value would make `save_layout` reject the whole call.
 */
function whole(size: number | null): number | null {
	if (size === null || !Number.isFinite(size)) return null;
	return Math.round(size);
}

function normalize(stored: LayoutSize | null): LayoutSize {
	return {
		width: whole(clamp(stored?.width ?? null)),
		height: whole(clamp(stored?.height ?? null))
	};
}

/** A layout nobody has dragged answers both sizes as `null`, so the page keeps its default. */
export async function loadLayout(key: string): Promise<LayoutSize> {
	if (isTauriRuntime()) {
		try {
			return normalize(await invokeCommand<LayoutSize | null>('get_layout', { key }));
		} catch (error) {
			console.warn('Failed to load the pane sizes from SQLite', error);
		}
	}
	return normalize(readLocal(key));
}

/** A size of `null` clears that side: a layout with neither size stops occupying a row. */
export async function saveLayout(key: string, size: LayoutSize): Promise<void> {
	const row: LayoutSize = { width: whole(size.width), height: whole(size.height) };
	writeLocal(key, row);
	if (!isTauriRuntime()) return;
	try {
		await invokeCommand('save_layout', { key, width: row.width, height: row.height });
	} catch (error) {
		console.warn('Failed to save the pane sizes to SQLite', error);
	}
}
