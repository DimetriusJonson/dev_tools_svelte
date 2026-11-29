import { flushSync, mount } from 'svelte';
import { get } from 'svelte/store';
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import RestPage from './+page.svelte';
import { restRequestKey } from '$lib/services/layout';
import { setLocale, t, type Translate } from '$lib/stores/i18n';
import { toasts } from '$lib/stores/toast';

interface Property {
	name: string;
	value: string;
}

interface Request {
	id: string;
	project_id: string | null;
	name: string;
	method: string;
	url: string;
	body: string;
	body_type: string;
	save_response: boolean;
	headers: Property[];
	form: Property[];
	multipart: Property[];
	files: Property[];
	response_body: string | null;
	response_headers: Property[];
	raw_request: string | null;
	response_status_line: string | null;
	request_tab: string;
	multipart_tab: string;
	response_tab: string;
	created_at: string;
	updated_at: string;
}

/** A variable row as `list_global_vars` answers it: a safe value is never in the list. */
interface VarRow {
	id: string;
	name: string;
	secure: boolean;
	value: string | null;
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

/** A request whose header value carries a template, so every guard below has a reason. */
function templatedRequest(): Request {
	return {
		id: 'aaaaaaaa-0000-4000-8000-000000000001',
		project_id: null,
		name: 'Tokened',
		method: 'GET',
		url: 'https://example.com/p',
		body: '',
		body_type: 'json',
		save_response: false,
		headers: [{ name: 'Authorization', value: 'Bearer {{ token }}' }],
		form: [],
		multipart: [],
		files: [],
		response_body: null,
		response_headers: [],
		raw_request: null,
		response_status_line: null,
		// Reopened on the Raw tab, where the substitution hint belongs.
		request_tab: 'raw',
		multipart_tab: 'fields',
		response_tab: 'response',
		created_at: '2026-01-01 00:00:00',
		updated_at: '2026-01-01 00:00:00'
	};
}

/** A request whose only template is a plain variable, so the export never asks. */
function plainTemplatedRequest(): Request {
	return { ...templatedRequest(), headers: [{ name: 'X-Host', value: '{{ host }}' }] };
}

/** A request whose template came from the Query table, so the URL holds it percent-encoded
 *  the way `buildQuery` writes it: `%7B%7B%20host%20%7D%7D`. */
function queryTemplatedRequest(): Request {
	return {
		...templatedRequest(),
		headers: [],
		url: 'https://example.com/p?id=%7B%7B%20host%20%7D%7D&keep=a%20b'
	};
}

/** A request whose template sits in a `Cookies` row, i.e. in the `Cookie` header value. */
function cookieTemplatedRequest(): Request {
	return {
		...templatedRequest(),
		headers: [{ name: 'Cookie', value: 'sid={{ host }}; other={{ token }}' }]
	};
}

let calls: Array<[string, Record<string, unknown>]>;
let executeFailure: string | null;
let written: string[];
let component: ReturnType<typeof mount> | undefined;

const say: Translate = (key, params) => get(t)(key, params);

/** A Rust command rejects with its error **string**, not an `Error`. */
function failBackend(text: string): never {
	throw text;
}

/** `layouts` is the `layout_state` table: one row per key, read by `get_layout`. */
function desktopBuild(
	request: Request,
	rows: VarRow[] = [],
	layouts: Record<string, { width: number | null; height: number | null }> = {}
): void {
	calls = [];
	executeFailure = null;
	(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {
		invoke: async (command: string, args: Record<string, unknown> = {}) => {
			calls.push([command, args]);
			if (command === 'list_rest_projects') return [];
			if (command === 'list_rest_requests') return [request];
			if (command === 'list_global_vars') return rows;
			if (command === 'reveal_global_var') return SECRET;
			if (command === 'get_layout') return layouts[String(args.key)] ?? null;
			if (command === 'save_layout') {
				layouts[String(args.key)] = {
					width: (args.width ?? null) as number | null,
					height: (args.height ?? null) as number | null
				};
			}
			if (command === 'execute_rest_request') {
				if (executeFailure) failBackend(executeFailure);
				return {
					status: 200,
					status_text: 'OK',
					status_line: 'HTTP/1.1 200 OK',
					body: '<ok/>',
					headers: [],
					language: 'xml',
					time_ms: 12,
					size: 5,
					is_attachment: false,
					is_binary: false,
					content_type: 'application/xml',
					attachment_name: null
				};
			}
			return null;
		}
	};
}

/** The browser build: no Tauri wire, so the request list and the selection read storage. */
function browserBuild(request: Request): void {
	calls = [];
	window.localStorage.setItem(
		'devtools.rest',
		JSON.stringify({ projects: [], requests: [request] })
	);
	window.localStorage.setItem('devtools.setting.rest.activeRequest', request.id);
}

function byText(text: string): HTMLButtonElement[] {
	return [...document.querySelectorAll('button')].filter(
		(button) => button.textContent?.trim() === text
	);
}

function byTitle(title: string): HTMLButtonElement | undefined {
	return [...document.querySelectorAll('button')].find(
		(button) => button.getAttribute('title') === title
	);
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

describe('rest page and global variables', () => {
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

	async function openPage(): Promise<void> {
		component = mount(RestPage, { target: document.body });
		flushSync();
		await until(() => {
			if (!document.body.textContent?.includes('Tokened')) throw new Error('not loaded');
		});
		flushSync();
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

	it('substitutes a plain variable and masks a safe one on the Raw tab', async () => {
		desktopBuild(templatedRequest(), [PLAIN_VAR, SECURE_VAR]);
		await openPage();

		expect(document.body.textContent).toContain('Bearer ********');
		expect(document.body.textContent).not.toContain('{{ token }}');
		expect(document.body.textContent).toContain(say('vars.rawHint'));
	});

	it('substitutes a template the Query table wrote into the URL', async () => {
		desktopBuild(queryTemplatedRequest(), [PLAIN_VAR, SECURE_VAR]);
		await openPage();

		// The Query table percent-encodes the braces and the spaces, so the preview has
		// to decode a value before it can find the template; a pair with no template
		// keeps the spelling the user typed.
		expect(document.body.textContent).toContain('id=v1');
		expect(document.body.textContent).toContain('keep=a%20b');
		expect(document.body.textContent).not.toContain('%7B%7B');
		expect(document.body.textContent).toContain(say('vars.rawHint'));
	});

	it('masks a safe variable the Query table wrote into the URL', async () => {
		const request = {
			...queryTemplatedRequest(),
			url: 'https://example.com/p?t=%7B%7B%20token%20%7D%7D'
		};
		desktopBuild(request, [PLAIN_VAR, SECURE_VAR]);
		await openPage();

		expect(document.body.textContent).toContain('t=********');
		expect(document.body.textContent).not.toContain(SECRET);
	});

	it('accepts a template in a cookie row and sends the request', async () => {
		desktopBuild(cookieTemplatedRequest(), [PLAIN_VAR, SECURE_VAR]);
		await openPage();

		// A cookie row is the `Cookie` header value, which the backend substitutes, so the
		// spaces of `{{ name }}` are not a validation error and the dump shows both renderings.
		expect(document.body.textContent).toContain('Cookie: sid=v1; other=********');
		expect(document.body.textContent).not.toContain('{{');
		expect(document.body.textContent).not.toContain(SECRET);

		byTitle(say('rest.execute'))?.click();
		await until(() => {
			expect(calls.some(([command]) => command === 'execute_rest_request')).toBe(true);
		});
		expect(messages().join(' ')).not.toContain(say('rest.validation.blocked'));
	});

	it('names nothing on the Raw tab when the request references no variable', async () => {
		const request = { ...templatedRequest(), headers: [] };
		desktopBuild(request);
		await openPage();
		expect(document.body.textContent).not.toContain(say('vars.rawHint'));
	});

	it('copies a cURL command with plain variables substituted', async () => {
		desktopBuild(plainTemplatedRequest(), [PLAIN_VAR, SECURE_VAR]);
		await openPage();

		byTitle(say('rest.curlMenu'))?.click();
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
		// The only notification is the copy itself: no question, no failure.
		expect(messages()).toEqual([say('common.copied')]);
	});

	it('asks about safe templates and replaces them with the real value', async () => {
		desktopBuild(templatedRequest(), [PLAIN_VAR, SECURE_VAR]);
		await openPage();

		byTitle(say('rest.curlMenu'))?.click();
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
		expect(written[0]).toContain(`Bearer ${SECRET}`);
		expect(calls.some(([command]) => command === 'reveal_global_var')).toBe(true);
		expect(document.body.textContent).not.toContain(say('vars.secureWarning'));
	});

	it('keeps the safe template as text when the answer is "Do not replace"', async () => {
		desktopBuild(templatedRequest(), [PLAIN_VAR, SECURE_VAR]);
		await openPage();

		byTitle(say('rest.curlMenu'))?.click();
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
		desktopBuild(templatedRequest(), [SECURE_VAR]);
		await openPage();

		byTitle(say('rest.curlMenu'))?.click();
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

	it('localizes a substitution failure instead of showing the backend code', async () => {
		desktopBuild(templatedRequest());
		executeFailure = 'unknown-var:token';
		await openPage();

		byTitle(say('rest.execute'))?.click();
		flushSync();
		await until(() => {
			expect(messages()).toContain(say('vars.unknown', { name: 'token' }));
		});
		expect(messages().join(' ')).not.toContain('unknown-var:');
	});

	it('refuses to send a templated request in the browser build', async () => {
		browserBuild(templatedRequest());
		await openPage();

		byTitle(say('rest.execute'))?.click();
		flushSync();
		await until(() => {
			expect(messages()).toContain(say('vars.desktopOnlySend'));
		});
		expect(vi.mocked(fetch)).not.toHaveBeenCalled();
	});

	it('refuses to export a templated request as cURL in the browser build', async () => {
		browserBuild(templatedRequest());
		await openPage();

		byTitle(say('rest.curlMenu'))?.click();
		flushSync();
		byText(say('rest.copyCurlPosix'))[0]?.click();
		flushSync();
		await until(() => {
			expect(messages()).toContain(say('vars.curlUnavailable'));
		});
		// Nothing was written out, so the toast stack holds only the refusal.
		expect(get(toasts)).toHaveLength(1);
		expect(written).toHaveLength(0);
	});

	it('restores the stored sizes of the request area into the layout', async () => {
		desktopBuild(templatedRequest(), [], {
			[restRequestKey('aaaaaaaa-0000-4000-8000-000000000001')]: { width: 420, height: 260 },
			'rest-explorer': { width: 340, height: null }
		});
		await openPage();
		await until(() => {
			const grid = document.querySelector(
				'[style*="grid-template-columns"]'
			) as HTMLElement | null;
			expect(grid?.style.gridTemplateColumns).toContain('420px');
			expect(document.body.innerHTML).toContain('height: 260px');
			expect(document.body.innerHTML).toContain('width: 340px');
		});
	});

	it('writes the request-area sizes under the row of the open request', async () => {
		desktopBuild(templatedRequest());
		await openPage();

		dragSeparator(say('rest.resizeBody'), 0, 60);
		dragSeparator(say('rest.resizeResponse'), 90);
		dragSeparator(say('rest.resizeExplorer'), 40);

		// The height drag keeps the width, the width drag keeps the height, and the
		// explorer column is stored globally — under no request id.
		const key = restRequestKey('aaaaaaaa-0000-4000-8000-000000000001');
		await until(() => {
			const saved = layoutCalls();
			expect(saved).toContainEqual({ key, width: 634, height: 400 });
			expect(saved).toContainEqual({ key, width: 724, height: 400 });
			expect(saved).toContainEqual({ key: 'rest-explorer', width: 320, height: null });
		});
	});
});
