import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { get } from 'svelte/store';
import SecureExportDialog from './SecureExportDialog.svelte';
import { setLocale, t } from '$lib/stores/i18n';
import type { Translate } from '$lib/stores/i18n';

const say: Translate = (key, params) => get(t)(key, params);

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

function mountDialog(): {
	replace: ReturnType<typeof vi.fn>;
	keep: ReturnType<typeof vi.fn>;
	cancel: ReturnType<typeof vi.fn>;
} {
	const replace = vi.fn();
	const keep = vi.fn();
	const cancel = vi.fn();
	component = mount(SecureExportDialog, {
		target: document.body,
		props: { onreplace: replace, onkeep: keep, oncancel: cancel }
	});
	flushSync();
	return { replace, keep, cancel };
}

describe('SecureExportDialog', () => {
	beforeEach(() => setLocale('en'));
	afterEach(() => {
		if (component) unmount(component);
		component = undefined;
	});

	it('asks the secure-export question with its three answers', () => {
		mountDialog();
		expect(document.getElementById('secure-export-heading')?.textContent?.trim()).toBe(
			say('vars.secureWarning')
		);
		expect(byLabel(say('vars.replace'))).toBeTruthy();
		expect(byLabel(say('vars.keepTemplates'))).toBeTruthy();
		expect(byLabel(say('common.cancel'))).toBeTruthy();
	});

	it('reports which answer was clicked', () => {
		const { replace, keep, cancel } = mountDialog();
		byLabel(say('vars.keepTemplates'))?.click();
		flushSync();
		expect(keep).toHaveBeenCalledTimes(1);
		expect(replace).not.toHaveBeenCalled();
		expect(cancel).not.toHaveBeenCalled();
	});

	it('localizes the question and its buttons', () => {
		setLocale('ru');
		mountDialog();
		expect(document.getElementById('secure-export-heading')?.textContent?.trim()).toBe(
			say('vars.secureWarning')
		);
		expect(byLabel(say('vars.replace'))).toBeTruthy();
		expect(byLabel(say('vars.keepTemplates'))).toBeTruthy();
		expect(byLabel(say('common.cancel'))).toBeTruthy();
	});
});
