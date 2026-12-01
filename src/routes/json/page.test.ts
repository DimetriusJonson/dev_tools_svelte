import { flushSync, mount, unmount } from 'svelte';
import { get } from 'svelte/store';
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import JsonPage from './+page.svelte';
import { setLocale, t } from '$lib/stores/i18n';
import type { Translate } from '$lib/stores/i18n';

/** The adapter passes no state of its own, so the page is pinned through what it renders. */
const editor = vi.hoisted(() => ({ saved: [] as unknown[] }));

vi.mock('$app/navigation', () => ({ goto: vi.fn(async () => {}) }));

vi.mock('$lib/services/db', async () => {
	const actual = await vi.importActual<typeof import('$lib/services/db')>('$lib/services/db');
	return {
		...actual,
		isTauriRuntime: () => false,
		loadEditorState: async () => null,
		saveEditorState: async (state: unknown) => {
			editor.saved.push(state);
		}
	};
});

/** jsdom lays out no text; CodeMirror's measure pass needs these to answer "no rectangles". */
const originalClientRects = Range.prototype.getClientRects;
const originalBoundingRect = Range.prototype.getBoundingClientRect;

beforeAll(() => {
	Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
	Range.prototype.getBoundingClientRect = () => new DOMRect();
});

afterAll(() => {
	Range.prototype.getClientRects = originalClientRects;
	Range.prototype.getBoundingClientRect = originalBoundingRect;
});

function stubMatchMedia(): void {
	vi.stubGlobal(
		'matchMedia',
		vi.fn(() => ({ matches: false, addEventListener: vi.fn(), removeEventListener: vi.fn() }))
	);
}

async function settle(): Promise<void> {
	for (let step = 0; step < 12; step += 1) {
		await Promise.resolve();
	}
	flushSync();
}

function editorText(index: number): string {
	const content = [...document.body.querySelectorAll('.cm-content')][index];
	if (!content) throw new Error(`no editor at index ${index}`);
	return content.textContent ?? '';
}

function gridWidth(): string {
	const grid = document.querySelector('[style*="grid-template-columns"]') as HTMLElement | null;
	if (!grid) throw new Error('no layout grid');
	return grid.style.gridTemplateColumns;
}

function storedWidth(key: string): number | null {
	const raw = localStorage.getItem(`devtools.layout.${key}`);
	return raw ? (JSON.parse(raw) as { width: number | null }).width : null;
}

function seedWidth(key: string, width: number): void {
	localStorage.setItem(`devtools.layout.${key}`, JSON.stringify({ width, height: null }));
}

function dragSeparator(label: string, dx: number): void {
	const handle = [...document.body.querySelectorAll('[role="separator"]')].find(
		(node) => node.getAttribute('aria-label') === label
	);
	if (!handle) throw new Error(`no resizer labelled "${label}"`);
	handle.dispatchEvent(new MouseEvent('pointerdown', { clientX: 500, clientY: 500, bubbles: true }));
	window.dispatchEvent(new MouseEvent('pointermove', { clientX: 500 + dx, clientY: 500 }));
	window.dispatchEvent(new MouseEvent('pointerup'));
	flushSync();
}

const say: Translate = (key, params) => get(t)(key, params);

let mounted: ReturnType<typeof mount> | null = null;

beforeEach(() => {
	setLocale('en');
	stubMatchMedia();
	Object.defineProperty(window, 'innerWidth', { value: 1600, configurable: true });
	localStorage.clear();
	editor.saved.length = 0;
	vi.useFakeTimers();
});

afterEach(() => {
	if (mounted) {
		unmount(mounted);
		mounted = null;
	}
	document.body.innerHTML = '';
	vi.useRealTimers();
	vi.unstubAllGlobals();
	localStorage.clear();
});

describe('/json adapter', () => {
	it('mounts the shared tool in JSON mode', async () => {
		mounted = mount(JsonPage, { target: document.body });
		await settle();

		expect(editorText(0)).toBe(say('formatter.sourcePlaceholderJson'));
		expect(document.querySelector('input[type="file"]')?.getAttribute('accept')).toContain(
			'application/json'
		);

	});

	it('reads and writes the JSON pane width only', async () => {
		seedWidth('xml', 400);
		seedWidth('json', 600);

		mounted = mount(JsonPage, { target: document.body });
		await settle();

		expect(gridWidth()).toContain('600px');

		dragSeparator(say('common.resizePanes'), 60);

		expect(storedWidth('json')).toBe(660);
		expect(storedWidth('xml')).toBe(400);

	});
});
