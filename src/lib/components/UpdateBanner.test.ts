import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import UpdateBanner from './UpdateBanner.svelte';
import { setLocale } from '$lib/stores/i18n';
import { updateState } from '$lib/stores/update';
import { IDLE_UPDATE_STATE } from '$lib/utils/update';

describe('UpdateBanner notes', () => {
	let component: ReturnType<typeof mount> | null = null;

	beforeEach(() => {
		setLocale('en');
		updateState.set(IDLE_UPDATE_STATE);
	});

	afterEach(async () => {
		if (component) await unmount(component);
		component = null;
		updateState.set(IDLE_UPDATE_STATE);
		setLocale('en');
		document.body.innerHTML = '';
	});

	it('shows notes in the active locale and follows a language switch', () => {
		updateState.set({
			phase: 'available',
			version: '1.2.0',
			notes: 'English fallback',
			notesI18n: { en: 'English notes', ru: 'Русские заметки' },
			percent: 0,
			message: null
		});
		component = mount(UpdateBanner, { target: document.body });
		flushSync();
		expect(document.body.textContent).toContain('English notes');

		setLocale('ru');
		flushSync();
		expect(document.body.textContent).toContain('Русские заметки');
		expect(document.body.textContent).not.toContain('English notes');
	});

	it('falls back to the manifest notes when the map has no entry', () => {
		updateState.set({
			...IDLE_UPDATE_STATE,
			phase: 'available',
			version: '1.2.0',
			notes: 'Fallback notes',
			notesI18n: null
		});
		component = mount(UpdateBanner, { target: document.body });
		flushSync();
		expect(document.body.textContent).toContain('Fallback notes');
	});
});
