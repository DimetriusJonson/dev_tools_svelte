import { flushSync, mount, unmount } from 'svelte';
import { get } from 'svelte/store';
import { beforeAll, afterAll, afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import XmlJsonFormatter from './FormatterPage.svelte';
import { draftShare } from '$lib/stores/share';
import { formatContent } from '$lib/utils/formatters';
import { setLocale, t } from '$lib/stores/i18n';
import { toasts } from '$lib/stores/toast';

type SavedState = {
	tool_key: string;
	content: string;
	indent: number;
	opt_format: boolean;
	opt_unescape: boolean;
};

/** The stored row the page reads on mount, and every payload the debounced autosave wrote. */
const editor = vi.hoisted(() => ({
	stored: null as SavedState | null,
	saved: [] as SavedState[]
}));

vi.mock('$app/navigation', () => ({
	goto: vi.fn(async () => {})
}));

vi.mock('$lib/services/db', async () => {
	const actual = await vi.importActual<typeof import('$lib/services/db')>('$lib/services/db');
	return {
		...actual,
		isTauriRuntime: () => false,
		loadEditorState: async () => editor.stored,
		saveEditorState: async (state: SavedState) => {
			editor.saved.push(state);
		},
		processLargeFile: async () => ({ output_path: '', bytes_in: 0, bytes_out: 0 })
	};
});

vi.mock('$lib/services/files', async () => ({
	basename: () => 'file.xml',
	formattedPath: () => 'result.xml',
	pickInputFile: async () => null,
	pickOutputFile: async () => null,
	sharedFileName: (name: string) => name,
	pickPartFile: async () => null
}));

vi.mock('$lib/utils/clipboard', () => ({
	copyText: async () => {}
}));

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

function render(mode: 'xml' | 'json'): ReturnType<typeof mount> {
	return mount(XmlJsonFormatter, { target: document.body, props: { mode } });
}

/** Runs the microtasks the mount-time state load and Svelte's own flush need, then repaints. */
async function settle(): Promise<void> {
	for (let step = 0; step < 12; step += 1) {
		await Promise.resolve();
	}
	flushSync();
}

function checkboxFor(label: string): HTMLInputElement {
	const wrapper = [...document.body.querySelectorAll('label')].find((node) =>
		node.textContent?.includes(label)
	);
	const input = wrapper?.querySelector('input[type="checkbox"]');
	if (!input) throw new Error(`no checkbox labelled "${label}"`);
	return input as HTMLInputElement;
}

beforeEach(() => {
	setLocale('en');
	stubMatchMedia();
	localStorage.clear();
	draftShare.set(null);
	editor.stored = null;
	editor.saved.length = 0;
	vi.useFakeTimers();
});

afterEach(() => {
	vi.useRealTimers();
	vi.unstubAllGlobals();
	localStorage.clear();
});

describe('XmlJsonFormatter', () => {
	it('formats through execute and hands the result to the Share page as a read-only draft', async () => {
		const navigation = await import('$app/navigation');
		const goto = navigation.goto as ReturnType<typeof vi.fn>;
		const component = render('xml');
		const instance = component as unknown as {
			setSource: (value: string) => void;
			execute: () => void;
			shareOutput: () => void;
		};

		instance.setSource('<root/>');
		instance.execute();
		flushSync();

		const expected = formatContent('xml', '<root/>', {
			indent: 4,
			doFormat: true,
			doUnescape: false
		});

		instance.shareOutput();
		flushSync();

		const draft = get(draftShare);
		expect(draft).not.toBeNull();
		expect(draft?.content).toBe(expected);
		expect(draft?.filename).toBe('snippet.xml');
		expect(draft?.contentType).toBe('application/xml');
		expect(draft?.language).toBe('xml');
		expect(draft?.readOnly).toBe(true);
		expect(goto).toHaveBeenCalledWith('/share');

		unmount(component);
	});

	it('starts with the Unescape option off and persists it off', async () => {
		const component = render('xml');
		await settle();

		expect(checkboxFor(get(t)('formatter.unescape')).checked).toBe(false);
		expect(checkboxFor(get(t)('formatter.format')).checked).toBe(true);

		vi.advanceTimersByTime(450);
		expect(editor.saved.at(-1)?.opt_unescape).toBe(false);

		unmount(component);
	});

	it('restores the Unescape option the stored state chose', async () => {
		editor.stored = {
			tool_key: 'xml',
			content: '<root/>',
			indent: 2,
			opt_format: true,
			opt_unescape: true
		};

		const component = render('xml');
		await settle();

		expect(checkboxFor(get(t)('formatter.unescape')).checked).toBe(true);

		unmount(component);
	});

	it('decodes entity-encoded markup only after Unescape is turned on', async () => {
		const component = render('xml');
		const instance = component as unknown as {
			setSource: (value: string) => void;
			execute: () => void;
			shareOutput: () => void;
		};
		const escaped = '&lt;root&gt;&lt;a&gt;1&lt;/a&gt;&lt;b/&gt;&lt;/root&gt;';

		instance.setSource(escaped);
		instance.execute();
		flushSync();
		instance.shareOutput();
		flushSync();

		// Off by default: the entities stay text, so there is no markup to format and no result.
		expect(get(draftShare)).toBeNull();
		expect(get(toasts).map((toast) => toast.message)).toContain(get(t)('formatter.invalid'));

		checkboxFor(get(t)('formatter.unescape')).click();
		await settle();
		instance.execute();
		flushSync();
		instance.shareOutput();
		flushSync();

		expect(get(draftShare)?.content).toBe(
			formatContent('xml', escaped, { indent: 4, doFormat: true, doUnescape: true })
		);

		unmount(component);
	});

	it('downloads in the browser through an anchor that is removed from the body', async () => {
		const createObjectURL = vi.fn(() => 'blob:http://localhost:5173/result.json');
		const revokeObjectURL = vi.fn();
		vi.stubGlobal('URL', { createObjectURL, revokeObjectURL } as unknown as typeof URL);

		const component = render('json');
		const instance = component as unknown as {
			setSource: (value: string) => void;
			execute: () => void;
			downloadOutput: () => Promise<void>;
		};

		instance.setSource('{"a":1}');
		instance.execute();
		flushSync();

		await instance.downloadOutput();
		flushSync();

		expect(createObjectURL).toHaveBeenCalled();
		// The anchor must not stay attached after the click, unlike the legacy path.
		expect([...document.body.children].filter((node) => node.tagName === 'A')).toHaveLength(0);
		expect(revokeObjectURL).toHaveBeenCalled();

		unmount(component);
	});

	/** Drags a resizer and releases the pointer — the moment the page persists the size. */
	function dragSeparator(label: string, dx: number, dy = 0): void {
		const handle = [...document.body.querySelectorAll('[role="separator"]')].find(
			(node) => node.getAttribute('aria-label') === label
		);
		if (!handle) throw new Error(`no resizer labelled "${label}"`);
		handle.dispatchEvent(new MouseEvent('pointerdown', { clientX: 500, clientY: 500, bubbles: true }));
		window.dispatchEvent(new MouseEvent('pointermove', { clientX: 500 + dx, clientY: 500 + dy }));
		window.dispatchEvent(new MouseEvent('pointerup'));
		flushSync();
	}

	function gridWidth(): string {
		const grid = document.querySelector('[style*="grid-template-columns"]') as HTMLElement | null;
		if (!grid) throw new Error('no layout grid');
		return grid.style.gridTemplateColumns;
	}

	it('restores the stored pane width and writes it back when the resizer is dragged', async () => {
		window.localStorage.setItem('devtools.layout.xml', JSON.stringify({ width: 400, height: null }));

		const component = render('xml');
		await settle();

		expect(gridWidth()).toContain('400px');

		dragSeparator(get(t)('common.resizePanes'), 80);
		expect(window.localStorage.getItem('devtools.layout.xml')).toBe(
			JSON.stringify({ width: 480, height: null })
		);

		unmount(component);
	});

	it('stores a whole-pixel width when a zoomed drag lands between pixels', async () => {
		window.localStorage.setItem('devtools.layout.xml', JSON.stringify({ width: 400, height: null }));

		const component = render('xml');
		await settle();

		dragSeparator(get(t)('common.resizePanes'), 80.6);

		expect(gridWidth()).toContain('481px');
		expect(window.localStorage.getItem('devtools.layout.xml')).toBe(
			JSON.stringify({ width: 481, height: null })
		);

		unmount(component);
	});

	it('keeps a separate pane width for each tool', async () => {
		window.localStorage.setItem('devtools.layout.xml', JSON.stringify({ width: 400, height: null }));
		window.localStorage.setItem('devtools.layout.json', JSON.stringify({ width: 500, height: null }));

		const component = render('json');
		await settle();

		expect(gridWidth()).toContain('500px');

		unmount(component);
	});
});