// Pure runtime probe: no `services/*` imports and no `@tauri-apps/*` imports live
// in utils/, so this is a local copy of the same check that `services/ipc.ts`
// owns on the IPC side. The two spellings must stay identical.
export function isTauriRuntime(): boolean {
	return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}