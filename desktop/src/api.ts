import { invoke } from "@tauri-apps/api/core";
import type {
	Column,
	ColumnMapping,
	ColumnType,
	ConnectionInfo,
	ExportSummary,
	ImportPreview,
	ImportSummary,
	PendingRequestInfo,
	RecordRow,
	Table,
	TabletStatus,
	Template,
} from "./types";

/** Typowane wywołania komend Tauri (backend Rust). */
export const api = {
	// Tabele (katalogi)
	listTables: () => invoke<Table[]>("list_tables"),
	getActiveTableId: () => invoke<string>("get_active_table_id"),
	createTable: (name: string) => invoke<Table>("create_table", { name }),
	renameTable: (id: string, name: string) =>
		invoke<Table>("rename_table", { id, name }),
	deleteTable: (id: string) => invoke<void>("delete_table", { id }),
	setActiveTable: (id: string) => invoke<void>("set_active_table", { id }),

	// Kolumny
	getColumns: () => invoke<Column[]>("get_columns"),
	addColumn: (
		label: string,
		colType: ColumnType,
		required: boolean,
		formula?: string | null,
	) =>
		invoke<Column>("add_column", {
			label,
			colType,
			required,
			formula: formula ?? null,
		}),
	updateColumn: (
		id: string,
		patch: {
			label?: string;
			colType?: ColumnType;
			required?: boolean;
			formula?: string;
		},
	) =>
		invoke<Column>("update_column", {
			id,
			label: patch.label ?? null,
			colType: patch.colType ?? null,
			required: patch.required ?? null,
			formula: patch.formula ?? null,
		}),
	deleteColumn: (id: string) => invoke<void>("delete_column", { id }),
	reorderColumns: (ids: string[]) =>
		invoke<Column[]>("reorder_columns", { ids }),

	// Wiersze
	listRecords: () => invoke<RecordRow[]>("list_records"),
	createRecord: () => invoke<RecordRow>("create_record"),
	updateRecord: (id: string, values: Record<string, unknown>) =>
		invoke<RecordRow>("update_record", { id, values }),
	deleteRecord: (id: string) => invoke<void>("delete_record", { id }),
	setRecordDone: (id: string, done: boolean) =>
		invoke<RecordRow>("set_record_done", { id, done }),

	// Podpisy
	clearSignature: (recordId: string, columnId: string) =>
		invoke<boolean>("clear_signature", { recordId, columnId }),
	clearAllSignatures: () => invoke<number>("clear_all_signatures"),

	// Szablony
	listTemplates: () => invoke<Template[]>("list_templates"),
	saveTemplate: (template: Template) =>
		invoke<Template>("save_template", { template }),
	deleteTemplate: (id: string) => invoke<void>("delete_template", { id }),

	// Czcionki
	listFontFamilies: () => invoke<string[]>("list_font_families"),
	downloadFontFromUrl: (url: string) =>
		invoke<string>("download_font_from_url", { url }),

	// Połączenie
	getConnectionInfo: () => invoke<ConnectionInfo>("get_connection_info"),
	selectInterface: (ip: string) =>
		invoke<ConnectionInfo>("select_interface", { ip }),
	getTabletStatus: () => invoke<TabletStatus>("get_tablet_status"),
	requestSignature: (recordId: string, columnId: string) =>
		invoke<PendingRequestInfo>("request_signature", { recordId, columnId }),
	cancelSignatureRequest: () => invoke<boolean>("cancel_signature_request"),

	// Pliki
	exportXlsx: (path: string, embedSignatures: boolean) =>
		invoke<ExportSummary>("export_xlsx", { path, embedSignatures }),
	exportCsv: (path: string) => invoke<ExportSummary>("export_csv", { path }),
	importPreview: (path: string) =>
		invoke<ImportPreview>("import_preview", { path }),
	importApply: (path: string, mappings: ColumnMapping[]) =>
		invoke<ImportSummary>("import_apply", { path, mappings }),
	generatePdf: (recordId: string | null, templateId: string, path: string) =>
		invoke<ExportSummary>("generate_pdf", { recordId, templateId, path }),
	readImageDataUrl: (path: string) =>
		invoke<string>("read_image_data_url", { path }),
};
