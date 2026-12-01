import { flushSync, mount, unmount } from 'svelte';
import { get } from 'svelte/store';
import type { Translate } from '$lib/stores/i18n';
import { beforeAll, afterAll, afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import FormatterPage from './FormatterPage.svelte';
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

/** Which build the page renders: `true` routes the file flow through the Tauri commands. */
const runtime = vi.hoisted(() => ({ desktop: false }));

/** What the native dialogs answer, and whether the clipboard accepted the text. */
const dialogs = vi.hoisted(() => ({ input: null as string | null, output: null as string | null }));
const clipboard = vi.hoisted(() => ({ accepts: true, written: [] as string[] }));

/** The backend calls the desktop file flow makes, plus the knobs that make them fail. */
const backend = vi.hoisted(() => ({
	written: [] as { path: string; content: string }[],
	processed: [] as Record<string, unknown>[],
	saveFails: false,
	processFails: false
}));

vi.mock('$app/navigation', () => ({
	goto: vi.fn(async () => {})
}));

vi.mock('$lib/services/db', async () => {
	const actual = await vi.importActual<typeof import('$lib/services/db')>('$lib/services/db');
	return {
		...actual,
		isTauriRuntime: () => runtime.desktop,
		loadEditorState: async () => editor.stored,
		saveEditorState: async (state: SavedState) => {
			editor.saved.push(state);
		},
		saveTextFile: async (path: string, content: string) => {
			if (backend.saveFails) throw new Error('disk full');
			backend.written.push({ path, content });
		},
		processLargeFile: async (args: Record<string, unknown>) => {
			if (backend.processFails) throw new Error('too large');
			backend.processed.push(args);
			return { output_path: '/tmp/catalog.formatted.xml', bytes_in: 12, bytes_out: 24 };
		}
	};
});

vi.mock('$lib/services/files', async () => {
	const actual = await vi.importActual<typeof import('$lib/services/files')>('$lib/services/files');
	return {
		...actual,
		pickInputFile: async () => dialogs.input,
		pickOutputFile: async () => dialogs.output,
		pickPartFile: async () => null
	};
});

vi.mock('$lib/utils/clipboard', () => ({
	copyText: async (text: string) => {
		if (!clipboard.accepts) return false;
		clipboard.written.push(text);
		return true;
	}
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

/** The window the page clamps its pane against. */
function setViewport(width: number): void {
	Object.defineProperty(window, 'innerWidth', { value: width, configurable: true });
}

let mounted: ReturnType<typeof mount> | null = null;

function render(mode: 'xml' | 'json'): ReturnType<typeof mount> {
	mounted = mount(FormatterPage, { target: document.body, props: { mode } });
	return mounted;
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

function buttonByLabel(label: string): HTMLButtonElement {
	const button = [...document.body.querySelectorAll('button')].find(
		(node) => node.getAttribute('aria-label') === label || node.getAttribute('title') === label
	);
	if (!button) throw new Error(`no button labelled "${label}"`);
	return button as HTMLButtonElement;
}

/** The header button that formats the picked file; its label is the only text it carries. */
function formatFileButton(say: Translate): HTMLButtonElement {
	const button = [...document.body.querySelectorAll('button')].find(
		(node) => node.getAttribute('aria-label') === say('common.format')
	);
	if (!button) throw new Error('no file-format button');
	return button as HTMLButtonElement;
}

function selectFileButton(say: Translate): HTMLButtonElement {
	const button = [...document.body.querySelectorAll('button')].find(
		(node) => node.textContent?.trim() === say('common.selectFile')
	);
	if (!button) throw new Error('no Select file button');
	return button as HTMLButtonElement;
}

/** The source panel's header line: the picked file name, or the localized "no file" text. */
function statusText(): string {
	const span = document.querySelector('[aria-label="Source content"] span[title]');
	if (!span) throw new Error('no source header');
	return span.textContent?.trim() ?? '';
}

/** What an editor shows: index 0 is the source pane, index 1 the result pane. */
function editorText(index: number): string {
	const content = [...document.body.querySelectorAll('.cm-content')][index];
	if (!content) throw new Error(`no editor at index ${index}`);
	return content.textContent ?? '';
}

/** jsdom 25 has no `Blob.text()`, so the picked file is a stub carrying only what the page reads.
 *  Svelte 5 delegates `change` to an ancestor, so the event has to bubble. */
function pickFile(name: string, content: string): void {
	const input = document.querySelector<HTMLInputElement>('input[type="file"]');
	if (!input) throw new Error('no file input');
	Object.defineProperty(input, 'files', {
		value: [{ name, text: async () => content }]
	});
	input.dispatchEvent(new Event('change', { bubbles: true }));
}

function gridWidth(): string {
	const grid = document.querySelector('[style*="grid-template-columns"]') as HTMLElement | null;
	if (!grid) throw new Error('no layout grid');
	return grid.style.gridTemplateColumns;
}

/** Drags a resizer and releases the pointer — the moment the page persists the size. */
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

/** The width a layout key currently holds in the browser mirror. */
function storedWidth(key: string): number | null {
	const raw = localStorage.getItem(`devtools.layout.${key}`);
	return raw ? (JSON.parse(raw) as { width: number | null }).width : null;
}

function seedWidth(key: string, width: number): void {
	localStorage.setItem(`devtools.layout.${key}`, JSON.stringify({ width, height: null }));
}

interface PageInstance {
	setSource: (value: string) => void;
	execute: () => void;
	escapeSource: () => void;
	shareOutput: () => void;
	downloadOutput: () => Promise<void>;
}

function instance(component: ReturnType<typeof mount>): PageInstance {
	return component as unknown as PageInstance;
}

const say: Translate = (key, params) => get(t)(key, params);

beforeEach(() => {
	setLocale('en');
	stubMatchMedia();
	setViewport(1024);
	vi.stubGlobal('URL', Object.assign({}, URL, {
		createObjectURL: vi.fn(() => 'blob:download'),
		revokeObjectURL: vi.fn()
	}));
	localStorage.clear();
	toasts.set([]);
	draftShare.set(null);
	editor.stored = null;
	editor.saved.length = 0;
	runtime.desktop = false;
	dialogs.input = null;
	dialogs.output = null;
	clipboard.accepts = true;
	clipboard.written.length = 0;
	backend.written.length = 0;
	backend.processed.length = 0;
	backend.saveFails = false;
	backend.processFails = false;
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

describe('FormatterPage', () => {
	it('formats through execute and hands the result to the Share page as a read-only draft', async () => {
		const navigation = await import('$app/navigation');
		const goto = navigation.goto as ReturnType<typeof vi.fn>;
		const component = render('xml');
		const page = instance(component);

		page.setSource('<root/>');
		page.execute();
		flushSync();

		const expected = formatContent('xml', '<root/>', {
			indent: 4,
			doFormat: true,
			doUnescape: false
		});

		page.shareOutput();
		flushSync();

		const draft = get(draftShare);
		expect(draft).not.toBeNull();
		expect(draft?.content).toBe(expected);
		expect(draft?.filename).toBe('snippet.xml');
		expect(draft?.contentType).toBe('application/xml');
		expect(draft?.language).toBe('xml');
		expect(draft?.readOnly).toBe(true);
		expect(goto).toHaveBeenCalledWith('/share');

	});

	it('shares a JSON draft when the page runs in JSON mode', async () => {
		const navigation = await import('$app/navigation');
		const goto = navigation.goto as ReturnType<typeof vi.fn>;
		const component = render('json');
		const page = instance(component);

		page.setSource('{"a":1}');
		page.execute();
		page.shareOutput();
		flushSync();

		const draft = get(draftShare);
		expect(draft?.filename).toBe('snippet.json');
		expect(draft?.contentType).toBe('application/json');
		expect(draft?.language).toBe('json');
		expect(goto).toHaveBeenCalledWith('/share');

	});

	it('leaves entity-encoded markup unformatted while unescape is off', async () => {
		const component = render('xml');
		const page = instance(component);
		await settle();

		page.setSource('&lt;root&gt;&lt;a&gt;1&lt;/a&gt;&lt;b/&gt;&lt;/root&gt;');
		page.execute();
		await vi.advanceTimersByTimeAsync(450);
		flushSync();

		expect(editorText(1)).toBe(say('formatter.outputPlaceholder'));
		expect(get(toasts).map((toast) => toast.message)).toEqual([say('formatter.invalid')]);
		expect(editor.saved.at(-1)).toMatchObject({ opt_unescape: false });

	});

	it('formats entity-encoded markup once the Unescape checkbox is clicked', async () => {
		const component = render('xml');
		const page = instance(component);
		await settle();

		page.setSource('&lt;root&gt;&lt;a&gt;1&lt;/a&gt;&lt;b/&gt;&lt;/root&gt;');
		checkboxFor(say('formatter.unescape')).click();
		page.execute();
		flushSync();

		expect(editorText(1)).toContain('<b/>');
		expect(get(toasts)).toHaveLength(0);

		await vi.advanceTimersByTimeAsync(450);
		expect(editor.saved.at(-1)).toMatchObject({ opt_unescape: true });

	});

	it('restores a stored unescape choice as a checked checkbox', async () => {
		editor.stored = {
			tool_key: 'xml',
			content: '',
			indent: 4,
			opt_format: true,
			opt_unescape: true
		};

		const component = render('xml');
		await settle();

		expect(checkboxFor(say('formatter.unescape')).checked).toBe(true);

	});

	it('does not leave an anchor attached to the document after a browser download', async () => {
		const component = render('xml');
		const page = instance(component);
		await settle();

		page.setSource('<root/>');
		page.execute();
		flushSync();

		await page.downloadOutput();

		expect(document.querySelectorAll('a[download]')).toHaveLength(0);

	});

	it('keeps the previous result when the content cannot be formatted', async () => {
		const component = render('xml');
		const page = instance(component);
		await settle();

		page.setSource('<root/>');
		page.execute();
		flushSync();
		expect(editorText(1)).toBe('<root/>');

		page.setSource('hello world');
		page.execute();
		flushSync();

		expect(editorText(1)).toBe('<root/>');
		expect(get(toasts).map((toast) => toast.message)).toEqual([say('formatter.invalid')]);

	});

	it('writes the escaped text into the result pane', async () => {
		const component = render('xml');
		const page = instance(component);
		await settle();

		page.setSource('<a href="x">1 & 2</a>');
		page.escapeSource();
		flushSync();

		expect(editorText(1)).toBe('&lt;a href=&quot;x&quot;&gt;1 &amp; 2&lt;/a&gt;');
		expect(get(toasts)).toHaveLength(0);

	});

	it('shows the copied state only when the clipboard accepted the text, and resets it', async () => {
		const component = render('xml');
		const page = instance(component);
		await settle();

		page.setSource('<root/>');
		page.execute();
		flushSync();

		const button = buttonByLabel(say('common.copy'));
		expect(button.disabled).toBe(false);
		const copyGlyph = button.querySelector('svg path')?.getAttribute('d');

		button.click();
		await settle();
		expect(clipboard.written).toEqual([editorText(1)]);
		expect(button.querySelector('svg path')?.getAttribute('d')).not.toBe(copyGlyph);

		await vi.advanceTimersByTimeAsync(1500);
		expect(button.querySelector('svg path')?.getAttribute('d')).toBe(copyGlyph);

	});

	it('keeps the copy icon untouched when the clipboard refuses the text', async () => {
		const component = render('xml');
		const page = instance(component);
		await settle();

		page.setSource('<root/>');
		page.execute();
		flushSync();

		clipboard.accepts = false;
		const button = buttonByLabel(say('common.copy'));
		const copyGlyph = button.querySelector('svg path')?.getAttribute('d');

		button.click();
		await settle();

		expect(clipboard.written).toEqual([]);
		expect(button.querySelector('svg path')?.getAttribute('d')).toBe(copyGlyph);

	});

	it('disables the result actions until the content has been formatted', async () => {
		const component = render('xml');
		const page = instance(component);
		await settle();

		expect(buttonByLabel(say('common.copy')).disabled).toBe(true);
		expect(buttonByLabel(say('common.download')).disabled).toBe(true);

		page.setSource('<root/>');
		page.execute();
		flushSync();

		expect(buttonByLabel(say('common.copy')).disabled).toBe(false);
		expect(buttonByLabel(say('common.download')).disabled).toBe(false);

	});

	it('does not rewrite the stored row when nothing changed', async () => {
		editor.stored = {
			tool_key: 'xml',
			content: '<root/>',
			indent: 4,
			opt_format: true,
			opt_unescape: false
		};

		const component = render('xml');
		await settle();

		await vi.advanceTimersByTimeAsync(450);
		expect(editor.saved).toHaveLength(0);

	});

	it('saves the editor state once after an edit', async () => {
		const component = render('xml');
		const page = instance(component);
		await settle();

		page.setSource('<root>\n</root>');
		await vi.advanceTimersByTimeAsync(450);

		expect(editor.saved).toHaveLength(1);
		expect(editor.saved[0]).toMatchObject({
			tool_key: 'xml',
			content: '<root>\n</root>',
			indent: 4,
			opt_format: true,
			opt_unescape: false
		});

	});

	it('restores the stored pane width and writes it back when the resizer is dragged', async () => {
		seedWidth('xml', 400);

		const component = render('xml');
		await settle();

		expect(gridWidth()).toContain('400px');

		dragSeparator(say('common.resizePanes'), 80);
		expect(storedWidth('xml')).toBe(480);

	});

	it('stores a whole-pixel width when a zoomed drag lands between pixels', async () => {
		seedWidth('xml', 400);

		const component = render('xml');
		await settle();

		dragSeparator(say('common.resizePanes'), 80.6);

		expect(gridWidth()).toContain('481px');
		expect(storedWidth('xml')).toBe(481);

	});

	it('keeps a separate pane width for each tool', async () => {
		seedWidth('xml', 400);
		seedWidth('json', 500);
		setViewport(1600);

		const component = render('json');
		await settle();

		expect(gridWidth()).toContain('500px');

	});

	it('leaves room for the controls and the result column when the window shrinks', async () => {
		seedWidth('xml', 1000);
		setViewport(1600);
		const component = render('xml');
		await settle();

		expect(gridWidth()).toBe('1000px 10px 232px 14px minmax(260px, 1fr)');

		// 900 minus the 540 px the resizer, controls, spacer and result pane need leaves 360.
		setViewport(900);
		window.dispatchEvent(new Event('resize'));
		flushSync();
		expect(gridWidth()).toBe('360px 10px 232px 14px minmax(260px, 1fr)');

		setViewport(700);
		window.dispatchEvent(new Event('resize'));
		flushSync();
		expect(gridWidth()).toBe('320px 10px 232px 14px minmax(260px, 1fr)');

	});

	it('writes the layout only when a resize really cut the pane', async () => {
		seedWidth('xml', 1000);
		const component = render('xml');
		await settle();

		expect(gridWidth()).toBe('484px 10px 232px 14px minmax(260px, 1fr)');

		window.dispatchEvent(new Event('resize'));
		flushSync();
		expect(storedWidth('xml')).toBe(1000);

		setViewport(700);
		window.dispatchEvent(new Event('resize'));
		flushSync();
		expect(storedWidth('xml')).toBe(320);

	});

	it('loads a picked file into the source editor in the browser build', async () => {
		const component = render('xml');
		await settle();

		pickFile('catalog.xml', '<root/>');
		await settle();

		expect(statusText()).toBe('catalog.xml');
		expect(editorText(0)).toBe('<root/>');

		formatFileButton(say).click();
		await settle();
		expect(editorText(1)).toBe('<root/>');

	});

	it('keeps the result when a browser-picked file cannot be formatted', async () => {
		const component = render('xml');
		const page = instance(component);
		await settle();

		page.setSource('<root/>');
		page.execute();
		flushSync();
		expect(editorText(1)).toBe('<root/>');

		pickFile('note.txt', 'hello world');
		await settle();

		formatFileButton(say).click();
		await settle();

		expect(editorText(1)).toBe('<root/>');
		expect(get(toasts).map((toast) => toast.message)).toEqual([say('formatter.invalid')]);

	});

	it('formats the picked file through the backend and reports the output path', async () => {
		runtime.desktop = true;
		dialogs.input = '/tmp/catalog.xml';
		dialogs.output = '/tmp/catalog.formatted.xml';

		const component = render('xml');
		await settle();

		selectFileButton(say).click();
		await settle();
		expect(statusText()).toBe('catalog.xml');

		formatFileButton(say).click();
		await settle();

		expect(backend.processed).toHaveLength(1);
		expect(backend.processed[0]).toMatchObject({
			input_path: '/tmp/catalog.xml',
			output_path: '/tmp/catalog.formatted.xml',
			mode: 'xml',
			indent: 4,
			do_format: true,
			do_unescape: false,
			do_escape: false
		});
		expect(statusText()).toBe(
			say('formatter.fileDone', { path: '/tmp/catalog.formatted.xml' })
		);

	});

	it('keeps the previous result and names the reason when the backend fails', async () => {
		runtime.desktop = true;
		dialogs.input = '/tmp/catalog.xml';
		dialogs.output = '/tmp/catalog.formatted.xml';
		backend.processFails = true;

		const component = render('xml');
		const page = instance(component);
		await settle();

		page.setSource('<root/>');
		page.execute();
		flushSync();
		expect(editorText(1)).toBe('<root/>');

		selectFileButton(say).click();
		await settle();
		formatFileButton(say).click();
		await settle();

		expect(editorText(1)).toBe('<root/>');
		// The header still names the file that is selected — only the toast reports the failure.
		expect(statusText()).toBe('catalog.xml');
		expect(get(toasts).map((toast) => toast.message)).toEqual([
			say('formatter.fileError', { message: 'too large' })
		]);

	});

	it('clears the stale saved-path status when the desktop write fails', async () => {
		runtime.desktop = true;
		dialogs.output = '/tmp/result.xml';
		backend.saveFails = true;

		const component = render('xml');
		const page = instance(component);
		await settle();

		page.setSource('<root/>');
		page.execute();
		await page.downloadOutput();
		flushSync();

		expect(backend.written).toHaveLength(0);
		expect(statusText()).toBe(say('common.noFile'));
		expect(get(toasts).map((toast) => toast.message)).toEqual(['disk full']);

	});

	it('writes the result file through the backend on the desktop', async () => {
		runtime.desktop = true;
		dialogs.output = '/tmp/result.xml';

		const component = render('xml');
		const page = instance(component);
		await settle();

		page.setSource('<root/>');
		page.execute();
		await page.downloadOutput();
		flushSync();

		expect(backend.written).toEqual([{ path: '/tmp/result.xml', content: '<root/>' }]);
		expect(statusText()).toBe(say('formatter.saved', { path: '/tmp/result.xml' }));

	});
});
