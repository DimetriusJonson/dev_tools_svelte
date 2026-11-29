import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import {
	loadLayout,
	MIN_PANE_PX,
	REST_EXPLORER_LAYOUT_KEY,
	restRequestKey,
	saveLayout,
	wsdlOperationKey
} from './layout';

// `isTauriRuntime()` looks for the internals object the Tauri WebView injects, and
// `invokeCommand` forwards through its `invoke`, so the fake is a command log plus a row map.
function asDesktop(rows: Record<string, { width: number | null; height: number | null }>): {
	calls: [string, Record<string, unknown>][];
} {
	const calls: [string, Record<string, unknown>][] = [];
	(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {
		invoke: async (command: string, args: Record<string, unknown> = {}) => {
			calls.push([command, args]);
			if (command === 'get_layout') return rows[String(args.key)] ?? null;
			if (command === 'save_layout') {
				rows[String(args.key)] = {
					width: (args.width ?? null) as number | null,
					height: (args.height ?? null) as number | null
				};
			}
			return null;
		}
	};
	return { calls };
}

function leaveDesktop(): void {
	delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
}

describe('layout keys', () => {
	it('names a request row by its id, spelled the same way as layout.rs', () => {
		expect(restRequestKey('r-1')).toBe('rest-request:r-1');
		expect(wsdlOperationKey('svc::op')).toBe('wsdl-operation:svc::op');
		expect(REST_EXPLORER_LAYOUT_KEY).toBe('rest-explorer');
	});
});

describe('loadLayout', () => {
	beforeEach(() => {
		window.localStorage.clear();
	});

	afterEach(leaveDesktop);

	it('answers both sizes as null for a layout nobody has dragged', async () => {
		expect(await loadLayout('xml')).toEqual({ width: null, height: null });
	});

	it('clamps a stored size up to the minimum pane the app allows', async () => {
		window.localStorage.setItem('devtools.layout.url', JSON.stringify({ width: null, height: 40 }));
		expect(await loadLayout('url')).toEqual({ width: null, height: MIN_PANE_PX });
	});

	it('reads a fractional row back as whole pixels', async () => {
		window.localStorage.setItem(
			'devtools.layout.xml',
			JSON.stringify({ width: 678.6000366210938, height: null })
		);
		expect(await loadLayout('xml')).toEqual({ width: 679, height: null });
	});

	it('reads the desktop row and keeps the spelling it was stored with', async () => {
		const { calls } = asDesktop({ 'rest-request:r-1': { width: 700, height: 260 } });
		expect(await loadLayout(restRequestKey('r-1'))).toEqual({ width: 700, height: 260 });
		expect(calls).toEqual([['get_layout', { key: 'rest-request:r-1' }]]);
	});

	it('falls back to the browser storage when the backend refuses', async () => {
		(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {
			invoke: async () => {
				throw new Error('database is locked');
			}
		};
		window.localStorage.setItem(
			'devtools.layout.xml',
			JSON.stringify({ width: 480, height: null })
		);
		expect(await loadLayout('xml')).toEqual({ width: 480, height: null });
	});
});

describe('saveLayout', () => {
	beforeEach(() => {
		window.localStorage.clear();
	});

	afterEach(leaveDesktop);

	it('mirrors the sizes into the browser storage without a backend', async () => {
		await saveLayout('url', { width: null, height: 320 });
		expect(window.localStorage.getItem('devtools.layout.url')).toBe(
			JSON.stringify({ width: null, height: 320 })
		);
	});

	it('sends the three snake_case arguments the command takes', async () => {
		const { calls } = asDesktop({});
		await saveLayout(restRequestKey('r-1'), { width: 640, height: 300 });
		expect(calls).toEqual([
			['save_layout', { key: 'rest-request:r-1', width: 640, height: 300 }]
		]);
	});

	it('round trips a per-request layout through the desktop row', async () => {
		const rows: Record<string, { width: number | null; height: number | null }> = {};
		asDesktop(rows);
		await saveLayout(wsdlOperationKey('svc::op'), { width: null, height: 410 });
		expect(await loadLayout(wsdlOperationKey('svc::op'))).toEqual({ width: null, height: 410 });
	});

	it('sends whole pixels when a drag lands on a fractional one', async () => {
		const { calls } = asDesktop({});
		await saveLayout('xml', { width: 678.6000366210938, height: 260.4 });
		expect(calls).toEqual([['save_layout', { key: 'xml', width: 679, height: 260 }]]);
		expect(window.localStorage.getItem('devtools.layout.xml')).toBe(
			JSON.stringify({ width: 679, height: 260 })
		);
	});

	it('drops a size the browser could not measure instead of sending it', async () => {
		const { calls } = asDesktop({});
		await saveLayout('url', { width: Number.NaN, height: 320 });
		expect(calls).toEqual([['save_layout', { key: 'url', width: null, height: 320 }]]);
	});
});
