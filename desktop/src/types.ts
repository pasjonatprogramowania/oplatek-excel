// Typy współdzielone z backendem Rust (serde rename_all = "camelCase").

export type ColumnType =
	"text" | "number" | "date" | "datetime" | "boolean" | "signature" | "formula";

export interface Column {
	id: string;
	key: string;
	label: string;
	colType: ColumnType;
	position: number;
	required: boolean;
	formula: string | null;
}

/** Katalog danych (tabela) - wiele niezależnych tabel w jednej bazie. */
export interface Table {
	id: string;
	name: string;
	createdAt: string;
	updatedAt: string;
}

export interface SignatureInfo {
	recordId: string;
	columnId: string;
	signedAt: string;
	dataUrl: string;
}

export type CellValue = string | number | boolean | null;

export interface RecordRow {
	id: string;
	values: Record<string, CellValue>;
	signatures: Record<string, SignatureInfo>;
	createdAt: string;
	updatedAt: string;
}

export type Align = "left" | "center" | "right";

interface BlockBase {
	id: string;
}

export interface MarkdownBlock extends BlockBase {
	kind: "markdown";
	text: string;
	align: Align;
	marginTopMm: number;
	marginBottomMm: number;
	fontSizePt: number;
	color: string | null;
	lineHeight: number;
}

export interface VariableBlock extends BlockBase {
	kind: "variable";
	columnId: string | null;
	label: string;
	align: Align;
	marginTopMm: number;
	marginBottomMm: number;
	fontSizePt: number;
}

export interface SignatureBlock extends BlockBase {
	kind: "signature";
	columnId: string | null;
	caption: string;
	align: Align;
	marginTopMm: number;
	marginBottomMm: number;
	widthMm: number;
}

export interface SpacerBlock extends BlockBase {
	kind: "spacer";
	heightMm: number;
}

export interface SeparatorBlock extends BlockBase {
	kind: "separator";
	marginTopMm: number;
	marginBottomMm: number;
}

export interface Columns2Block extends BlockBase {
	kind: "columns2";
	leftColumnId: string | null;
	rightColumnId: string | null;
	leftCaption: string;
	rightCaption: string;
	marginTopMm: number;
	marginBottomMm: number;
	fontSizePt: number;
}

export type Block =
	| MarkdownBlock
	| VariableBlock
	| SignatureBlock
	| SpacerBlock
	| SeparatorBlock
	| Columns2Block;

export type BlockKind = Block["kind"];

export interface Template {
	id: string;
	name: string;
	pageSize: "a4" | "a5";
	blocks: Block[];
	updatedAt: string;
}

export interface PendingRequestInfo {
	requestId: string;
	recordId: string;
	columnId: string;
	title: string;
	subtitle: string;
	createdAt: string;
}

export interface TabletStatus {
	connected: boolean;
	deviceName: string | null;
	platform: string | null;
	connectedAt: string | null;
	lastHeartbeatAt: string | null;
	pendingRequest: PendingRequestInfo | null;
}

export interface NetworkInterface {
	name: string;
	ip: string;
	recommended: boolean;
}

export interface ConnectionInfo {
	hostName: string;
	port: number;
	serverRunning: boolean;
	token: string;
	selectedIp: string;
	wsUrl: string;
	interfaces: NetworkInterface[];
	qrSvg: string;
	pairingJson: string;
	warning: string | null;
}

export interface ImportPreview {
	fileColumns: string[];
	suggestedMapping: (string | null)[];
	rowsCount: number;
	sampleRows: string[][];
}

export interface ImportSummary {
	importedRows: number;
	createdColumns: number;
	skippedColumns: number;
}

export interface ExportSummary {
	path: string;
	rows: number;
	columns: number;
	embeddedSignatures: number;
}

export type ImportTarget =
	| { kind: "existing"; columnId: string }
	| { kind: "new"; label: string; colType: ColumnType }
	| { kind: "skip" };

export interface ColumnMapping {
	fileColumn: string;
	target: ImportTarget;
}

export interface SignatureSavedEvent {
	requestId: string;
	recordId: string;
	columnId: string;
	signedAt: string;
}
