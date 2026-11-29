import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import Toaster from './Toaster.svelte';
import { dismissToast, notify, toasts } from '$lib/stores/toast';

interface FakeAnimation {
	keyframes: unknown;
	options: unknown;
	playState: 'running' | 'idle' | 'finished';
	currentTime: number;
	effect: unknown;
	onfinish: (() => void) | null;
	cancel(): void;
	finish(): void;
}

let animations: FakeAnimation[] = [];
let target: HTMLDivElement;
let app: ReturnType<typeof mount> | null = null;

/** jsdom has no Web Animations API; the stub lets the test decide when a transition ends. */
function animate(this: Element, keyframes: unknown, options: unknown): FakeAnimation {
	const animation: FakeAnimation = {
		keyframes,
		options,
		playState: 'running',
		currentTime: 0,
		effect: null,
		onfinish: null,
		cancel() {
			animation.playState = 'idle';
		},
		finish() {
			animation.playState = 'finished';
			animation.onfinish?.();
		}
	};
	animations.push(animation);
	return animation;
}

async function flushMicrotasks(): Promise<void> {
	await Promise.resolve();
	await new Promise((resolve) => setTimeout(resolve, 0));
}

/** Runs every queued animation to its end, including the ones it spawns. */
async function finishAnimations(): Promise<void> {
	for (let guard = 0; guard < 50; guard += 1) {
		const running = animations.filter((animation) => animation.playState === 'running');
		if (running.length === 0) {
			await flushMicrotasks();
			if (!animations.some((animation) => animation.playState === 'running')) return;
			continue;
		}
		for (const animation of running) animation.finish();
		await flushMicrotasks();
	}
	throw new Error('animations did not finish');
}

function toastElement(): HTMLElement | null {
	return target.querySelector<HTMLElement>('.pointer-events-auto');
}

describe('Toaster', () => {
	const originalAnimate = Element.prototype.animate;

	beforeEach(() => {
		toasts.set([]);
		animations = [];
		Element.prototype.animate = animate as unknown as typeof Element.prototype.animate;
		target = document.createElement('div');
		document.body.appendChild(target);
		app = mount(Toaster, { target });
	});

	afterEach(() => {
		if (app) unmount(app);
		app = null;
		target.remove();
		Element.prototype.animate = originalAnimate;
	});

	it('keeps a dismissed toast on screen until its exit transition ends', async () => {
		const id = notify('hello', 'info');
		flushSync();
		await finishAnimations();

		expect(toastElement()?.textContent).toContain('hello');

		dismissToast(id);
		flushSync();

		// The element is still in the DOM while the outro runs — removing it on the spot
		// would be the blink this transition exists to avoid.
		expect(toastElement()).not.toBeNull();
		expect(animations.some((animation) => animation.playState === 'running')).toBe(true);

		await finishAnimations();
		expect(toastElement()).toBeNull();
	});

	it('leaves the entrance to the transition instead of a CSS animation', async () => {
		notify('hello', 'info');
		flushSync();
		await finishAnimations();

		// A running CSS animation overrides the transition's inline opacity/transform, so a
		// toast closed within its first 180 ms would vanish instead of fading.
		expect(toastElement()?.classList.contains('fade-in')).toBe(false);
	});
});
