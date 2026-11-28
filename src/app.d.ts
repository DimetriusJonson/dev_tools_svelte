/// SvelteKit ambient declarations for the browser build.
/// The app renders only in the browser (ssr = false); these document the globals
/// the pages rely on (the Tauri IPC shim, CodeMirror measure stubs in tests).
declare global {
	interface Window {
		__TAURI_INTERNALS__?: unknown;
	}
}

export {};
