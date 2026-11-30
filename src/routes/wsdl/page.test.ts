import { flushSync, mount } from 'svelte';
import { get } from 'svelte/store';
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import WsdlPage from './+page.svelte';
import { wsdlOperationKey } from '$lib/services/layout';
import { setLocale, t, type Translate } from '$lib/stores/i18n';
import { toasts } from '$lib/stores/toast';

interface Property {
	name: string;
	value: string;
}

interface VarRow {
	id: string;
	name: string;
	secure: boolean;
	value: string | null;
}

interface WsdlEndpoint {
	id: string;
	url: string;
	soap_version: string;
	soap_action: string;
	port_name: string;
	binding_name: string;
}

interface WsdlOperation {
	id: string;
	name: string;
	soap_version: string;
	soap_action: string;
	endpoint_count: number;
}

interface WsdlService {
	id: string;
	name: string;
	operations: WsdlOperation[];
}

interface WsdlFileSummary {
	id: string;
	project_id: string;
	name: string;
	source_url: string;
	warnings: string[];
	services: WsdlService[];
	imported_at: string;
}

interface WsdlState {
	endpoint_id: string;
	request_body: string;
	headers: Property[];
	save_response: boolean;
	response_body: string;
	response_headers: Property[];
	raw_request: string;
	response_status_line: string;
}

interface WsdlOperationDetail {
	id: string;
	name: string;
	service_id: string;
	service_name: string;
	soap_version: string;
	soap_action: string;
	input_element: string;
	output_element: string;
	input_template: string;
	endpoints: WsdlEndpoint[];
	state: WsdlState;
}

const PLAIN_VAR: VarRow = {
	id: 'aaaaaaaa-0000-4000-8000-0000000000a1',
	name: 'host',
	secure: false,
	value: 'v1'
};

const SECURE_VAR: VarRow = {
	id: 'aaaaaaaa-0000-4000-8000-0000000000a2',
	name: 'token',
	secure: true,
	value: null
};

const SECRET = 's3cret';

const endpoint: WsdlEndpoint = {
	id: 'ep-1',
	url: 'https://example.com/soap',
	soap_version: 'soap11',
	soap_action: 'urn:demo:echo',
	port_name: 'EchoPort',
	binding_name: 'EchoBinding'
};

function operationDetail(body: string, headers: Property[]): WsdlOperationDetail {
	return {
		id: 'svc::Op',
		name: 'CloseSession',
		service_id: 'svc',
		service_name: 'EchoService',
		soap_version: 'soap11',
		soap_action: 'urn:demo:echo',
		input_element: 'echo',
		output_element: 'echoResponse',
		input_template: body,
		endpoints: [endpoint],
		state: {
			endpoint_id: '',
			request_body: body,
			headers,
			save_response: false,
			response_body: '',
			response_headers: [],
			raw_request: '',
			response_status_line: ''
		}
	};
}

function wsdlFile(headers: Property[], body: string): WsdlFileSummary {
	return {
		id: 'file-1',
		project_id: 'p-1',
		name: 'echo.wsdl',
		source_url: 'http://127.0.0.1:9000/echo?wsdl',
		warnings: [],
		services: [{ id: 'svc', name: 'EchoService', operations: [{ id: 'svc::Op', name: 'CloseSession', soap_version: 'soap11', soap_action: 'urn:demo:echo', endpoint_count: 1 }] }],
		imported_at: '2026-11-22 10:00:00'
	};
}

let calls: Array<[string, Record<string, unknown>]>;
let written: string[];
let component: ReturnType<typeof mount> | undefined;

const say: Translate = (key, params) => get(t)(key, params);

/** A Rust command rejects with its error **string**, not an `Error`. */
function failBackend(text: string): never {
	throw text;
}

/** `layouts` is the `layout_state` table: one row per key, read by `get_layout`. */
function desktopBuild(
	rows: VarRow[],
	detail: WsdlOperationDetail,
	layouts: Record<string, { width: number | null; height: number | null }> = {},
	/** How many request bodies of the file `count_wsdl_edited_templates` reports. */
	editedTemplates = 0
): void {
	calls = [];
	written = [];
	(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {
		invoke: async (command: string, args: Record<string, unknown> = {}) => {
			calls.push([command, args]);
			if (command === 'list_wsdl_projects') return [];
			if (command === 'list_wsdl_files') return [wsdlFile(detail.state.headers, detail.state.request_body)];
			if (command === 'load_wsdl_selection') return { project_id: '', operation_id: 'svc::Op' };
			if (command === 'get_wsdl_operation') return detail;
			if (command === 'list_global_vars') return rows;
			if (command === 'count_wsdl_edited_templates') return editedTemplates;
			if (command === 'import_wsdl') {
				return {
					summary: wsdlFile(detail.state.headers, detail.state.request_body),
					reimported: true,
					warnings: []
				};
			}
			if (command === 'get_layout') return layouts[String(args.key)] ?? null;
			if (command === 'save_layout') {
				layouts[String(args.key)] = {
					width: (args.width ?? null) as number | null,
					height: (args.height ?? null) as number | null
				};
			}
			if (command === 'reveal_global_var') {
				if (detail.state.request_body.includes('boom')) failBackend('secret-store:boom');
				return SECRET;
			}
			return null;
		}
	};
}

/** The browser build: no Tauri wire, so the page renders the desktop stub. */
function browserBuild(): void {
	calls = [];
	written = [];
	delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
}

function byText(text: string): HTMLButtonElement[] {
	return [...document.querySelectorAll('button')].filter((button) => button.textContent?.trim() === text);
}

function byTitle(title: string): HTMLButtonElement[] {
	return [...document.querySelectorAll('button')].filter((button) => button.getAttribute('title') === title);
}

function messages(): string[] {
	return get(toasts).map((item) => item.message);
}

async function until(fn: () => void): Promise<void> {
	let attempts = 0;
	for (;;) {
		try {
			fn();
			return;
		} catch (caught) {
			if (++attempts > 80) throw caught instanceof Error ? caught : new Error(String(caught));
			await new Promise((resolve) => setTimeout(resolve, 10));
		}
	}
}

const originalClientRects = Range.prototype.getClientRects;
const originalRect = Range.prototype.getBoundingClientRect;

beforeAll(() => {
	// jsdom lays out no text, so CodeMirror's measure pass would throw on a Range.
	Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
	Range.prototype.getBoundingClientRect = () => new DOMRect();
});

afterAll(() => {
	Range.prototype.getClientRects = originalClientRects;
	Range.prototype.getBoundingClientRect = originalRect;
});

beforeEach(() => {
	setLocale('en');
	toasts.set([]);
	written = [];
	delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
	window.localStorage.clear();
	// The pane clamps read the viewport, so the dragged sizes are the same in every run.
	Object.defineProperty(window, 'innerWidth', { value: 1600, configurable: true });
	Object.defineProperty(window, 'innerHeight', { value: 900, configurable: true });
	(window as unknown as Record<string, unknown>).matchMedia = () => ({
		matches: false,
		addEventListener: () => {},
		removeEventListener: () => {}
	});
	// `copyText` prefers the async clipboard whenever the context is secure.
	Object.defineProperty(window, 'isSecureContext', { value: true, configurable: true });
	Object.defineProperty(navigator, 'clipboard', {
		value: { writeText: async (text: string) => written.push(text) },
		configurable: true
	});
	vi.stubGlobal('fetch', vi.fn(async () => ({ ok: true, status: 200 })));
});

afterEach(() => {
	try {
		component?.unmount();
	} catch {
		/* the page may already be gone */
	}
	component = undefined;
	document.body.innerHTML = '';
	delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
	window.localStorage.clear();
	vi.unstubAllGlobals();
});

async function openPage(detail: WsdlOperationDetail): Promise<void> {
	component = mount(WsdlPage, { target: document.body });
	flushSync();
	await until(() => {
		if (!document.body.textContent?.includes('CloseSession')) throw new Error('not loaded');
	});
	flushSync();
	// The export buttons live on the request `Raw` tab.
	byText(say('wsdl.tabRaw'))[0]?.click();
	flushSync();
}

/** Opens the `…` menu of the file that owns the selected operation. */
function openFileMenu(): void {
	const button = document.querySelector<HTMLButtonElement>(`button[aria-label="${say('wsdl.fileMenu')}"]`);
	expect(button, 'the file actions button is rendered').toBeTruthy();
	(button as HTMLButtonElement).click();
	flushSync();
}

function menuItem(label: string): HTMLButtonElement | undefined {
	return [...document.querySelectorAll<HTMLButtonElement>('[role="menu"] [role="menuitem"]')].find(
		(node) => node.textContent?.trim() === label
	);
}

/** Drags a resizer and releases the pointer — the moment the page persists the size. */
function dragSeparator(label: string, dx: number, dy = 0): void {
	const handle = [...document.querySelectorAll('[role="separator"]')].find(
		(node) => node.getAttribute('aria-label') === label
	);
	if (!handle) throw new Error(`no resizer labelled "${label}"`);
	handle.dispatchEvent(new MouseEvent('pointerdown', { clientX: 500, clientY: 500, bubbles: true }));
	window.dispatchEvent(new MouseEvent('pointermove', { clientX: 500 + dx, clientY: 500 + dy }));
	window.dispatchEvent(new MouseEvent('pointerup'));
	flushSync();
}

function layoutCalls(): Array<Record<string, unknown>> {
	return calls.filter(([command]) => command === 'save_layout').map(([, args]) => args);
}

function commandCalls(name: string): Array<Record<string, unknown>> {
	return calls.filter(([command]) => command === name).map(([, args]) => args);
}

/** Style classes CodeMirror's style module generates, as opposed to its own `cm-*` markup. */
function highlightClasses(line: Element | null): string[] {
	if (!line) return [];
	return [...line.querySelectorAll('span[class]')]
		.map((span) => span.getAttribute('class') ?? '')
		.filter((cls) => !cls.startsWith('cm-'));
}

function lineWith(text: string): Element | null {
	return (
		[...document.querySelectorAll('.cm-line')].find((line) =>
			line.textContent?.includes(text)
		) ?? null
	);
}

describe('wsdl page cURL export', () => {
	it('renders the cURL buttons on the desktop Raw tab', async () => {
		const detail = operationDetail('<echo>hi</echo>', []);
		desktopBuild([PLAIN_VAR], detail);
		await openPage(detail);

		expect(byTitle(say('rest.curlMenu'))).toHaveLength(1);
		byTitle(say('rest.curlMenu'))[0]?.click();
		flushSync();
		expect(byText(say('rest.copyCurlPosix'))).toHaveLength(1);
		expect(byText(say('rest.copyCurlWindows'))).toHaveLength(1);
	});

	it('keeps the request Raw dump scrollable', async () => {
		const detail = operationDetail('<echo>hi</echo>', []);
		desktopBuild([], detail);
		await openPage(detail);

		const dump = document.querySelector(`[aria-label="${say('wsdl.tabRaw')}"]`);
		expect(dump).toBeTruthy();
		expect(dump?.closest('.cm-scroller')).toBeTruthy();
		// The tab body container is a block, not a flex column, so the branch has to fill
		// it with `h-full` and lay its own rows out as a flex column. With `flex-1` the
		// branch grows to its content height instead, the panel clips it, and the dump
		// gets no vertical scrollbar.
		const branch = dump?.closest('.cm-editor')?.parentElement?.parentElement?.parentElement;
		expect(branch?.classList.contains('h-full')).toBe(true);
		expect(branch?.classList.contains('flex-col')).toBe(true);
		expect(branch?.classList.contains('flex-1')).toBe(false);
	});

	it('highlights the envelope markup on the request Raw tab', async () => {
		const detail = operationDetail('<echo>hi</echo>', []);
		desktopBuild([], detail);
		// jsdom lays out nothing, so CodeMirror would render only the first line of the dump
		// and the envelope line would never reach the DOM. A viewport with a plausible line
		// height makes the whole exchange measurable.
		const originalElementRect = HTMLElement.prototype.getBoundingClientRect;
		HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
			return this.classList.contains('cm-line')
				? new DOMRect(0, 0, 1200, 18)
				: new DOMRect(0, 0, 1200, 900);
		};
		try {
			await openPage(detail);

			const envelope = lineWith('<soap:Envelope');
			expect(envelope, 'the dump shows the envelope').toBeTruthy();
			expect(highlightClasses(envelope).length).toBeGreaterThan(0);
			// The framing above the payload is text, not markup, so it keeps no highlight.
			expect(highlightClasses(lineWith('POST /soap HTTP/1.1'))).toEqual([]);
		} finally {
			HTMLElement.prototype.getBoundingClientRect = originalElementRect;
		}
	});

	it('renders no cURL buttons in the browser build', async () => {
		browserBuild();
		component = mount(WsdlPage, { target: document.body });
		flushSync();
		await until(() => {
			if (!document.body.textContent?.includes(say('wsdl.desktopOnly'))) throw new Error('stub not rendered');
		});
		expect(byTitle(say('rest.curlMenu'))).toHaveLength(0);
		expect(byText(say('rest.copyCurlPosix'))).toHaveLength(0);
	});

	it('copies a cURL command with plain variables substituted', async () => {
		const detail = operationDetail('<echo>{{ host }}</echo>', [{ name: 'X-Host', value: '{{ host }}' }]);
		desktopBuild([PLAIN_VAR], detail);
		await openPage(detail);

		byTitle(say('rest.curlMenu'))[0]?.click();
		flushSync();
		byText(say('rest.copyCurlPosix'))[0]?.click();
		flushSync();
		await until(() => {
			expect(written).toHaveLength(1);
		});
		expect(written[0]).toContain('v1');
		expect(written[0]).not.toContain('{{');
		// No safe variable was referenced, so nothing was asked and nothing revealed.
		expect(document.body.textContent).not.toContain(say('vars.secureWarning'));
		expect(calls.some(([command]) => command === 'reveal_global_var')).toBe(false);
		expect(messages()).toEqual([say('common.copied')]);
	});

	it('asks about safe templates and replaces them with the real value', async () => {
		const detail = operationDetail('<echo>{{ token }}</echo>', []);
		desktopBuild([PLAIN_VAR, SECURE_VAR], detail);
		await openPage(detail);

		byTitle(say('rest.curlMenu'))[0]?.click();
		flushSync();
		byText(say('rest.copyCurlPosix'))[0]?.click();
		flushSync();
		await until(() => {
			expect(document.body.textContent).toContain(say('vars.secureWarning'));
		});
		expect(written).toHaveLength(0);

		byText(say('vars.replace'))[0].click();
		flushSync();
		await until(() => {
			expect(written).toHaveLength(1);
		});
		expect(written[0]).toContain(SECRET);
		expect(calls.some(([command]) => command === 'reveal_global_var')).toBe(true);
		expect(document.body.textContent).not.toContain(say('vars.secureWarning'));
	});

	it('keeps the safe template as text when the answer is "do not replace"', async () => {
		const detail = operationDetail('<echo>{{ token }}</echo>', []);
		desktopBuild([PLAIN_VAR, SECURE_VAR], detail);
		await openPage(detail);

		byTitle(say('rest.curlMenu'))[0]?.click();
		flushSync();
		byText(say('rest.copyCurlWindows'))[0]?.click();
		flushSync();
		await until(() => {
			expect(document.body.textContent).toContain(say('vars.secureWarning'));
		});

		byText(say('vars.keepTemplates'))[0].click();
		flushSync();
		await until(() => {
			expect(written).toHaveLength(1);
		});
		expect(written[0]).toContain('{{ token }}');
		expect(written[0]).not.toContain(SECRET);
		expect(calls.some(([command]) => command === 'reveal_global_var')).toBe(false);
	});

	it('copies nothing when the safe-variable question is cancelled', async () => {
		const detail = operationDetail('<echo>{{ token }}</echo>', []);
		desktopBuild([SECURE_VAR], detail);
		await openPage(detail);

		byTitle(say('rest.curlMenu'))[0]?.click();
		flushSync();
		byText(say('rest.copyCurlPosix'))[0]?.click();
		flushSync();
		await until(() => {
			expect(document.body.textContent).toContain(say('vars.secureWarning'));
		});

		byText(say('common.cancel'))[0].click();
		flushSync();
		expect(written).toHaveLength(0);
		expect(document.body.textContent).not.toContain(say('vars.secureWarning'));
		expect(get(toasts)).toHaveLength(0);
	});

	it('blocks the export when no endpoint is picked', async () => {
		const detail = operationDetail('<echo>{{ host }}</echo>', []);
		detail.endpoints = [];
		desktopBuild([PLAIN_VAR], detail);
		await openPage(detail);

		byTitle(say('rest.curlMenu'))[0]?.click();
		flushSync();
		byText(say('rest.copyCurlPosix'))[0]?.click();
		flushSync();
		await until(() => {
			expect(messages()).toContain(say('wsdl.noEndpoint'));
		});
		expect(written).toHaveLength(0);
	});

	it('localizes a safe-value failure instead of showing the backend code', async () => {
		const detail = operationDetail('<echo>{{ token }} boom</echo>', []);
		desktopBuild([SECURE_VAR], detail);
		await openPage(detail);

		byTitle(say('rest.curlMenu'))[0]?.click();
		flushSync();
		byText(say('rest.copyCurlPosix'))[0]?.click();
		flushSync();
		await until(() => {
			expect(document.body.textContent).toContain(say('vars.secureWarning'));
		});

		byText(say('vars.replace'))[0].click();
		flushSync();
		await until(() => {
			expect(messages()).toContain(say('vars.secretStore', { message: 'boom' }));
		});
		expect(messages().join(' ')).not.toContain('secret-store:');
		expect(written).toHaveLength(0);
	});

	it('restores the stored height of the operation area', async () => {
		const detail = operationDetail('<echo>hi</echo>', []);
		desktopBuild([], detail, {
			[wsdlOperationKey('svc::Op')]: { width: null, height: 260 },
			'wsdl-explorer': { width: 340, height: null }
		});
		await openPage(detail);

		await until(() => {
			expect(document.body.innerHTML).toContain('grid-template-rows: 260px');
			expect(document.body.innerHTML).toContain('width: 340px');
		});
	});

	it('writes the operation height under its own row and the explorer width globally', async () => {
		const detail = operationDetail('<echo>hi</echo>', []);
		desktopBuild([], detail);
		await openPage(detail);

		dragSeparator(say('wsdl.resizeBody'), 0, 60);
		dragSeparator(say('wsdl.resizeExplorer'), 40);

		await until(() => {
			const saved = layoutCalls();
			expect(saved).toContainEqual({
				key: wsdlOperationKey('svc::Op'),
				width: null,
				height: 400
			});
			expect(saved).toContainEqual({ key: 'wsdl-explorer', width: 320, height: null });
		});
	});
});

describe('wsdl page file refresh', () => {
	it('asks about changed templates and changes nothing on «Отмена»', async () => {
		const detail = operationDetail('<edited/>', []);
		desktopBuild([], detail, {}, 2);
		await openPage(detail);

		openFileMenu();
		menuItem(say('wsdl.refreshFile'))?.click();
		flushSync();

		await until(() => {
			expect(document.body.textContent).toContain(say('wsdl.refreshOverwrite'));
		});
		expect(document.querySelector('[role="dialog"]')).toBeTruthy();

		byText(say('common.cancel'))[0]?.click();
		flushSync();

		await until(() => {
			expect(document.querySelector('[role="dialog"]')).toBeNull();
		});
		expect(commandCalls('import_wsdl')).toHaveLength(0);
		expect(commandCalls('save_wsdl_operation_state')).toHaveLength(0);
		expect(messages()).toHaveLength(0);
	});

	it('re-imports with the bodies rewritten when the answer is «Да»', async () => {
		const detail = operationDetail('<edited/>', []);
		desktopBuild([], detail, {}, 1);
		await openPage(detail);

		openFileMenu();
		menuItem(say('wsdl.refreshFile'))?.click();
		await until(() => {
			expect(document.body.textContent).toContain(say('wsdl.refreshOverwrite'));
		});

		byText(say('wsdl.resetConfirmYes'))[0]?.click();
		await until(() => {
			expect(commandCalls('import_wsdl')).toHaveLength(1);
		});
		expect(commandCalls('import_wsdl')[0]).toEqual({
			project_id: 'p-1',
			url: 'http://127.0.0.1:9000/echo?wsdl',
			reset_templates: true
		});
		await until(() => {
			expect(messages()).toContain(say('wsdl.reimportedReset', { name: 'echo.wsdl' }));
		});
		// The open operation survives the re-import, so its panel is re-read.
		expect(commandCalls('get_wsdl_operation')).toContainEqual({ operation_id: 'svc::Op' });
	});

	it('re-imports and keeps the bodies when the answer is «Нет»', async () => {
		const detail = operationDetail('<edited/>', []);
		desktopBuild([], detail, {}, 3);
		await openPage(detail);

		openFileMenu();
		menuItem(say('wsdl.refreshFile'))?.click();
		await until(() => {
			expect(document.body.textContent).toContain(say('wsdl.refreshOverwrite'));
		});

		byText(say('wsdl.resetConfirmNo'))[0]?.click();
		await until(() => {
			expect(commandCalls('import_wsdl')).toHaveLength(1);
		});
		expect(commandCalls('import_wsdl')[0]).toEqual({
			project_id: 'p-1',
			url: 'http://127.0.0.1:9000/echo?wsdl',
			reset_templates: false
		});
		await until(() => {
			expect(messages()).toContain(say('wsdl.reimported', { name: 'echo.wsdl' }));
		});
		expect(messages()).not.toContain(say('wsdl.reimportedReset', { name: 'echo.wsdl' }));
	});

	it('refreshes without a question when no template was changed', async () => {
		const detail = operationDetail('<echo>hi</echo>', []);
		desktopBuild([], detail, {}, 0);
		await openPage(detail);

		openFileMenu();
		menuItem(say('wsdl.refreshFile'))?.click();

		await until(() => {
			expect(commandCalls('import_wsdl')).toHaveLength(1);
		});
		expect(commandCalls('count_wsdl_edited_templates')).toEqual([{ id: 'file-1' }]);
		expect(document.body.textContent).not.toContain(say('wsdl.refreshOverwrite'));
	});

	it('names the item and the question in Russian', async () => {
		setLocale('ru');
		const detail = operationDetail('<edited/>', []);
		desktopBuild([], detail, {}, 1);
		await openPage(detail);

		openFileMenu();
		menuItem('Обновить')?.click();

		await until(() => {
			expect(document.body.textContent).toContain('Перезаписать измененные шаблоны?');
			expect(byText('Да')).toHaveLength(1);
			expect(byText('Нет')).toHaveLength(1);
			expect(byText('Отменить')).toHaveLength(1);
		});

		byText('Да')[0]?.click();
		await until(() => {
			expect(messages()).toContain('WSDL обновлён: сохранённые тела и ответы перезаписались');
		});
	});

	it('refuses the refresh in the browser build without any backend call', async () => {
		browserBuild();
		component = mount(WsdlPage, { target: document.body });
		flushSync();
		await until(() => {
			if (!document.body.textContent?.includes(say('wsdl.desktopOnly'))) throw new Error('stub not rendered');
		});

		expect(document.querySelector(`button[aria-label="${say('wsdl.fileMenu')}"]`)).toBeNull();
		expect(commandCalls('count_wsdl_edited_templates')).toHaveLength(0);
		expect(commandCalls('import_wsdl')).toHaveLength(0);
	});
});
