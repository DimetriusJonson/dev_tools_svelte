// Single IPC seam for the frontend: everything that crosses the Tauri boundary
// (`isTauriRuntime` + `invokeCommand`) lives here and only here. The browser
// build never reaches this module's `@tauri-apps/api` import because every
// caller gates on `isTauriRuntime()` before invoking.
export function isTauriRuntime(): boolean {
	return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export async function invokeCommand<T>(command: string, args?: Record<string, unknown>): Promise<T> {
	const { invoke } = await import('@tauri-apps/api/core');
	return invoke<T>(command, args);
}