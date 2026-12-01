import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import ModalDialog from './ModalDialog.svelte';
import type { DialogAction } from './ModalDialog.svelte';
import { setLocale } from '$lib/stores/i18n';

let component: ReturnType<typeof mount> | undefined;

function dialog(): HTMLElement | null {
	return document.querySelector<HTMLElement>('[role="dialog"]');
}

function buttons(): HTMLButtonElement[] {
	return Array.from(dialog()?.querySelectorAll<HTMLButtonElement>('button') ?? []);
}

function byLabel(label: string): HTMLButtonElement | undefined {
	return buttons().find((button) => button.textContent?.trim() === label);
}

function mountDialog(actions: DialogAction[], heading = 'Replace the edited bodies?'): void {
	component = mount(ModalDialog, {
		target: document.body,
		props: { heading, headingId: 'unit-heading', actions }
	});
	flushSync();
}

describe('ModalDialog', () => {
	beforeEach(() => setLocale('en'));
	afterEach(() => {
		if (component) unmount(component);
		component = undefined;
	});

	it('names the dialog by its heading', () => {
		mountDialog([{ label: 'Yes', onclick: () => {} }]);
		const panel = dialog();
		expect(panel?.getAttribute('aria-modal')).toBe('true');
		expect(panel?.getAttribute('aria-labelledby')).toBe('unit-heading');
		expect(document.getElementById('unit-heading')?.textContent?.trim()).toBe(
			'Replace the edited bodies?'
		);
	});

	it('marks only the affirmative answer with the accent pill', () => {
		mountDialog([
			{ label: 'Yes', onclick: () => {}, primary: true },
			{ label: 'No', onclick: () => {} }
		]);
		expect(byLabel('Yes')?.className).toContain('bg-[var(--accent)]');
		expect(byLabel('No')?.className).not.toContain('bg-[var(--accent)]');
	});

	it('runs the handler of the clicked answer only', () => {
		const yes = vi.fn();
		const no = vi.fn();
		mountDialog([
			{ label: 'Yes', onclick: yes, primary: true },
			{ label: 'No', onclick: no }
		]);
		byLabel('No')?.click();
		flushSync();
		expect(yes).not.toHaveBeenCalled();
		expect(no).toHaveBeenCalledTimes(1);
	});
});
