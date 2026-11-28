import { derived, get, writable } from 'svelte/store';

export type Locale = 'en' | 'ru';


export type { Dictionary } from "./en";
import { en } from "./en";
import type { Dictionary } from "./en";
import { ru } from "./ru";
export { en, ru };

const dictionaries: Record<Locale, Dictionary> = { en, ru };

function detectLocale(): Locale {
	if (typeof window !== 'undefined') {
		const stored = window.localStorage.getItem('devtools.locale');
		if (stored === 'en' || stored === 'ru') return stored;
		const language = window.navigator.language || '';
		return language.toLowerCase().startsWith('ru') ? 'ru' : 'en';
	}
	return 'en';
}

export const locale = writable<Locale>(detectLocale());

if (typeof document !== 'undefined') {
	document.documentElement.lang = get(locale);
}

export function setLocale(next: Locale): void {
	locale.set(next);
	if (typeof window !== 'undefined') {
		window.localStorage.setItem('devtools.locale', next);
		document.documentElement.lang = next;
	}
}

export type Translate = (key: string, params?: Record<string, string | number>) => string;

export const t = derived(locale, ($locale) => {
	const dictionary = dictionaries[$locale];
	return (key: string, params?: Record<string, string | number>): string => {
		const template = dictionary[key] ?? en[key] ?? key;
		if (!params) return template;
		return template.replace(/\{(\w+)\}/g, (match: string, name: string) =>
			Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : match
		);
	};
});
