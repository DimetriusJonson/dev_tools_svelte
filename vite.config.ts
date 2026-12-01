/// <reference types="vitest/config" />
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vitest/config';

// CodeMirror 6 is statically imported by `CodeMirrorEditor.svelte`, so Rollup would put the whole
// stack into one vendor chunk and `npm run build` warns about its size. Splitting by dependency
// family keeps every chunk under the 500 kB threshold without touching the component.
// `@codemirror/view` and `@codemirror/state` stay together: they are cyclically linked, and
// separating them makes Rollup report a circular chunk. The same rule drives the other two groups:
// `lang-*` import `autocomplete`/`lint` and `basicSetup` imports `language`, so the language side
// has to carry `language`, `autocomplete` and `lint` or `codemirror-features` and
// `codemirror-languages` become mutually dependent.
const codemirrorChunks: Array<[string, RegExp]> = [
	['codemirror-view', /node_modules\/(?:@codemirror\/view|@codemirror\/state)\//],
	['codemirror-features', /node_modules\/(?:codemirror|@codemirror\/(?:commands|search))\//],
	[
		'codemirror-languages',
		/node_modules\/(?:@codemirror\/(?:language|lang-[^/]+|autocomplete|lint|theme-one-dark)|@lezer\/[^/]+)\//
	]
];

export default defineConfig({
	plugins: [sveltekit()],
	server: {
		port: 1420,
		strictPort: true,
		host: 'localhost'
	},
	test: {
		include: ['src/**/*.{test,spec}.{js,ts}'],
		environment: 'jsdom',
		// Node ≥ 25 shadows jsdom's storage with its own `localStorage` accessor; see src/test/setup.ts.
		setupFiles: ['./src/test/setup.ts'],
		server: {
			deps: {
				inline: [/svelte/]
			}
		}
	},
	resolve: {
		conditions: ['browser']
	},
	build: {
		rollupOptions: {
			output: {
				manualChunks(id) {
					if (!id.includes('node_modules')) return;
					for (const [name, pattern] of codemirrorChunks) {
						if (pattern.test(id)) return name;
					}
				}
			}
		}
	}
});
