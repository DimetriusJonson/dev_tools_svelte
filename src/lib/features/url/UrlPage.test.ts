import { flushSync, mount, unmount } from 'svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import UrlPage from './UrlPage.svelte';
import { setLocale, t } from '$lib/stores/i18n';

/** Runs the microtasks the mount-time load needs, then repaints. */
async function settle(): Promise<void> {
	for (let step = 0; step < 12; step += 1) {
		await Promise.resolve();
	}
	flushSync();
}

/** Drags a resizer and releases the pointer — the moment the page persists the size. */
function dragSeparator(label: string, dy: number): void {
	const handle = [...document.body.querySelectorAll('[role="separator"]')].find(
		(node) => node.getAttribute('aria-label') === label
	);
	if (!handle) throw new Error(`no resizer labelled "${label}"`);
	handle.dispatchEvent(new MouseEvent('pointerdown', { clientX: 500, clientY: 500, bubbles: true }));
	window.dispatchEvent(new MouseEvent('pointermove', { clientX: 500, clientY: 500 + dy }));
	window.dispatchEvent(new MouseEvent('pointerup'));
	flushSync();
}

function paneHeight(): string {
	const pane = document.querySelector('[style^="height:"]') as HTMLElement | null;
	if (!pane) throw new Error('no resizable pane');
	return pane.style.height;
}

beforeEach(() => {
	setLocale('en');
	localStorage.clear();
	vi.stubGlobal(
		'matchMedia',
		vi.fn(() => ({ matches: false, addEventListener: vi.fn(), removeEventListener: vi.fn() }))
	);
});

afterEach(() => {
	localStorage.clear();
	vi.unstubAllGlobals();
});

describe('UrlPage pane layout', () => {
	let component: ReturnType<typeof mount> | undefined;

	afterEach(() => {
		if (component) unmount(component);
		component = undefined;
		document.body.innerHTML = '';
	});

	it('restores the stored pane height and writes it back when the resizer is dragged', async () => {
		window.localStorage.setItem('devtools.layout.url', JSON.stringify({ width: null, height: 300 }));

		component = mount(UrlPage, { target: document.body });
		await settle();

		expect(paneHeight()).toBe('300px');

		dragSeparator(get(t)('common.resizePanes'), 60);
		expect(window.localStorage.getItem('devtools.layout.url')).toBe(
			JSON.stringify({ width: null, height: 360 })
		);
	});
});
