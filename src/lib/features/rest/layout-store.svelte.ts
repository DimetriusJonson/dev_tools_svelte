import {
	REST_EXPLORER_LAYOUT_KEY,
	loadLayout,
	restRequestKey,
	saveLayout
} from '$lib/services/layout';
import type { RestRequest } from '$lib/services/rest';

/**
 * The three panes of the request page: the explorer column (the page's own, shared by
 * every request) and the two sizes of the request/response area, which belong to the
 * selected request and are stored under its id.
 */
export function createLayoutStore(source: {
	activeId: () => string | null;
	active: () => RestRequest | null;
}) {
	let explorerWidth = $state(280);
	let requestWidth = $state(600);
	let topHeight = $state(340);
	let resizingExplorer = $state(false);
	let resizingSplit = $state(false);
	let resizingHeight = $state(false);

	// A drag measures through getBoundingClientRect, so a browser zoom or a fractional device
	// pixel ratio produces a fractional size; SQLite stores whole pixels, so a clamped size is
	// rounded here and the pane on screen is exactly the number that gets saved.
	function clampExplorer(value: number): number {
		const max = typeof window === 'undefined' ? 480 : Math.min(480, window.innerWidth - 640);
		return Math.round(Math.min(Math.max(value, 220), Math.max(240, max)));
	}

	function clampRequestWidth(value: number): number {
		const max =
			typeof window === 'undefined'
				? 1000
				: Math.max(380, window.innerWidth - explorerWidth - 340);
		return Math.round(Math.min(Math.max(value, 360), max));
	}

	function clampTopHeight(value: number): number {
		const max = typeof window === 'undefined' ? 700 : Math.max(180, window.innerHeight - 300);
		return Math.round(Math.min(Math.max(value, 160), max));
	}

	/** The sizes a page with no stored row opens with. */
	function initialSizes(): void {
		explorerWidth = clampExplorer(280);
		requestWidth = clampRequestWidth(Math.round((window.innerWidth - explorerWidth) * 0.48));
		topHeight = clampTopHeight(Math.round((window.innerHeight - 220) * 0.5));
	}

	async function loadExplorerWidth(): Promise<void> {
		const stored = await loadLayout(REST_EXPLORER_LAYOUT_KEY);
		if (stored.width !== null) explorerWidth = clampExplorer(stored.width);
	}

	/** A request that was left with a tall response panel reopens that way. */
	function restore(id: string): void {
		void loadLayout(restRequestKey(id)).then((stored) => {
			if (source.activeId() !== id) return;
			if (stored.width !== null) requestWidth = clampRequestWidth(stored.width);
			if (stored.height !== null) topHeight = clampTopHeight(stored.height);
		});
	}

	function saveRequest(): void {
		const active = source.active();
		if (!active) return;
		void saveLayout(restRequestKey(active.id), { width: requestWidth, height: topHeight });
	}

	function saveExplorer(): void {
		void saveLayout(REST_EXPLORER_LAYOUT_KEY, { width: explorerWidth, height: null });
	}

	function startExplorerResize(event: PointerEvent): void {
		event.preventDefault();
		resizingExplorer = true;
		const startX = event.clientX;
		const startWidth = explorerWidth;
		const move = (moveEvent: PointerEvent) => {
			explorerWidth = clampExplorer(startWidth + moveEvent.clientX - startX);
		};
		const stop = () => {
			resizingExplorer = false;
			window.removeEventListener('pointermove', move);
			window.removeEventListener('pointerup', stop);
			saveExplorer();
		};
		window.addEventListener('pointermove', move);
		window.addEventListener('pointerup', stop);
	}

	function startSplitResize(event: PointerEvent): void {
		event.preventDefault();
		resizingSplit = true;
		const startX = event.clientX;
		const startWidth = requestWidth;
		const move = (moveEvent: PointerEvent) => {
			requestWidth = clampRequestWidth(startWidth + moveEvent.clientX - startX);
		};
		const stop = () => {
			resizingSplit = false;
			window.removeEventListener('pointermove', move);
			window.removeEventListener('pointerup', stop);
			saveRequest();
		};
		window.addEventListener('pointermove', move);
		window.addEventListener('pointerup', stop);
	}

	function startHeightResize(event: PointerEvent): void {
		event.preventDefault();
		resizingHeight = true;
		const startY = event.clientY;
		const startHeight = topHeight;
		const move = (moveEvent: PointerEvent) => {
			topHeight = clampTopHeight(startHeight + moveEvent.clientY - startY);
		};
		const stop = () => {
			resizingHeight = false;
			window.removeEventListener('pointermove', move);
			window.removeEventListener('pointerup', stop);
			saveRequest();
		};
		window.addEventListener('pointermove', move);
		window.addEventListener('pointerup', stop);
	}

	function onWindowResize(): void {
		// The window fires this event for every pixel of a drag-resize, so a resize that clamped
		// nothing must not rewrite the stored rows — only a pane the new window really cut is
		// persisted, which keeps a size chosen on a wide screen from being lost by a momentary
		// narrow window.
		const explorer = clampExplorer(explorerWidth);
		const width = clampRequestWidth(requestWidth);
		const height = clampTopHeight(topHeight);
		if (explorer === explorerWidth && width === requestWidth && height === topHeight) return;
		explorerWidth = explorer;
		requestWidth = width;
		topHeight = height;
		saveExplorer();
		saveRequest();
	}

	return {
		get explorerWidth() {
			return explorerWidth;
		},
		get requestWidth() {
			return requestWidth;
		},
		get topHeight() {
			return topHeight;
		},
		get resizingExplorer() {
			return resizingExplorer;
		},
		get resizingSplit() {
			return resizingSplit;
		},
		get resizingHeight() {
			return resizingHeight;
		},
		clampExplorer,
		clampRequestWidth,
		clampTopHeight,
		initialSizes,
		loadExplorerWidth,
		restore,
		saveRequest,
		startExplorerResize,
		startSplitResize,
		startHeightResize,
		onWindowResize
	};
}
