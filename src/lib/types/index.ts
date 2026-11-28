// Wire-shape types shared with the Tauri backend (`src-tauri/src/...`), kept out of
// `services/` so the IPC seam stays the only place that knows about command plumbing.

export interface EditorStateRecord {
	tool_key: string;
	content: string;
	indent: number;
	opt_format: boolean;
	opt_unescape: boolean;
}

export interface ProcessFileRequest {
	input_path: string;
	output_path: string;
	mode: 'xml' | 'json';
	indent: number;
	do_format: boolean;
	do_unescape: boolean;
	do_escape: boolean;
}

export interface ProcessFileResult {
	output_path: string;
	bytes_in: number;
	bytes_out: number;
}