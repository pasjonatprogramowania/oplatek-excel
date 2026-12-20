import { useEffect, useMemo, useRef, useState } from "react";
import {
	DndContext,
	PointerSensor,
	closestCenter,
	useSensor,
	useSensors,
	type DragEndEvent,
} from "@dnd-kit/core";
import {
	SortableContext,
	useSortable,
	verticalListSortingStrategy,
	arrayMove,
} from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { open } from "@tauri-apps/plugin-dialog";
import DOMPurify from "dompurify";
import { marked } from "marked";
import {
	Columns2,
	Columns3,
	Download,
	GripVertical,
	Image as ImageIcon,
	Minus,
	Move,
	PenLine,
	Plus,
	Save,
	Space,
	Table2,
	Trash2,
	Type,
	Variable as VariableIcon,
} from "lucide-react";
import { api } from "../api";
import {
	RichMarkdownEditor,
	type MarkdownEditorApi,
} from "./RichMarkdownEditor";
import type {
	Align,
	Block,
	BlockKind,
	Column,
	ColumnSlot,
	ColumnsBlock,
	ImageBlock,
	Layer,
	PageMargins,
	RecordRow,
	TableBlock,
	Template,
} from "../types";
import { ConfirmDialog } from "./ui";
import type { ToastKind } from "./ui";

interface TemplateEditorProps {
	templates: Template[];
	columns: Column[];
	records: RecordRow[];
	toast: (message: string, kind?: ToastKind) => void;
	onTemplatesChanged: () => Promise<void>;
}

const PX_PER_MM = 3.78;

const KIND_META: Record<BlockKind, { label: string; icon: typeof Type }> = {
	markdown: { label: "Markdown / Tekst", icon: Type },
	variable: { label: "Zmienna", icon: VariableIcon },
	signature: { label: "Podpis", icon: PenLine },
	spacer: { label: "Odstęp", icon: Space },
	separator: { label: "Separator", icon: Minus },
	columns2: { label: "2 kolumny", icon: Columns2 },
	columns: { label: "Kolumny", icon: Columns3 },
	table: { label: "Tabela", icon: Table2 },
	image: { label: "Obraz", icon: ImageIcon },
	absolute: { label: "Pozycjonowany", icon: Move },
};

/** Bloki dostępne w palecie (absolute powstaje przez opakowanie istniejącego bloku). */
const PALETTE_KINDS = (Object.keys(KIND_META) as BlockKind[]).filter(
	(kind) => kind !== "absolute",
);

/** Domyślna liczba kolumn nowego bloku układu i maksymalna dozwolona. */
const DEFAULT_COLUMNS_COUNT = 3;
const MAX_COLUMNS_COUNT = 12;

function makeId(): string {
	return typeof crypto.randomUUID === "function"
		? crypto.randomUUID()
		: `blok-${Date.now()}-${Math.random().toString(16).slice(2)}`;
}

function newBlock(kind: BlockKind, columnId: string | null = null): Block {
	const id = makeId();
	switch (kind) {
		case "markdown":
			return {
				kind,
				id,
				text: "",
				align: "left",
				marginTopMm: 0,
				marginBottomMm: 0,
				marginLeftMm: 0,
				marginRightMm: 0,
				fontSizePt: 11,
				color: null,
				lineHeight: 1,
			};
		case "variable":
			return {
				kind,
				id,
				columnId,
				label: "",
				align: "left",
				marginTopMm: 0,
				marginBottomMm: 0,
				marginLeftMm: 0,
				marginRightMm: 0,
				fontSizePt: 11,
			};
		case "signature":
			return {
				kind,
				id,
				columnId,
				caption: "",
				align: "left",
				marginTopMm: 0,
				marginBottomMm: 0,
				marginLeftMm: 0,
				marginRightMm: 0,
				widthMm: 70,
			};
		case "spacer":
			return { kind, id, heightMm: 10 };
		case "separator":
			return { kind, id, marginTopMm: 2, marginBottomMm: 2 };
		case "columns2":
			return {
				kind,
				id,
				leftColumnId: null,
				rightColumnId: columnId,
				leftCaption: "",
				rightCaption: "",
				marginTopMm: 2,
				marginBottomMm: 0,
				marginLeftMm: 0,
				marginRightMm: 0,
				fontSizePt: 11,
				align: "left",
			};
		case "columns":
			return {
				kind,
				id,
				columns: Array.from({ length: DEFAULT_COLUMNS_COUNT }, (_, index) => ({
					columnId: index === 0 ? columnId : null,
					caption: "",
				})),
				marginTopMm: 2,
				marginBottomMm: 0,
				marginLeftMm: 0,
				marginRightMm: 0,
				fontSizePt: 11,
				gapMm: 12,
				align: "left",
			};
		case "table":
			return {
				kind,
				id,
				rows: [
					["Kolumna 1", "Kolumna 2"],
					["", ""],
				],
				columnWidthsMm: [],
				headerBackground: "#f1f5f9",
				borderColor: "#94a3b8",
				borderWidthPt: 0.5,
				striped: false,
				cellPaddingPt: 5,
				fontSizePt: 11,
				align: "left",
				marginTopMm: 2,
				marginBottomMm: 2,
				marginLeftMm: 0,
				marginRightMm: 0,
			};
		case "image":
			return {
				kind,
				id,
				source: "",
				widthMm: 70,
				heightMm: null,
				keepAspect: true,
				align: "left",
				marginTopMm: 2,
				marginBottomMm: 2,
				marginLeftMm: 0,
				marginRightMm: 0,
			};
		case "absolute":
			return {
				kind,
				id,
				xMm: 10,
				yMm: 10,
				layer: "above",
				child: newBlock("markdown"),
			};
	}
}

function displayValue(column: Column, record: RecordRow | undefined): string {
	if (!record) return "";
	const value = record.values[column.id];
	if (value === null || value === undefined) return "";
	if (typeof value === "boolean") return value ? "tak" : "nie";
	if (column.colType === "datetime") return String(value).replace("T", " ");
	return String(value);
}

function interpolate(
	text: string,
	columns: Column[],
	record: RecordRow | undefined,
): string {
	return text.replace(/\{\{\s*([^{}]+?)\s*\}\}/g, (match, key: string) => {
		const column = columns.find(
			(item) =>
				item.key === key ||
				item.id === key ||
				item.label.toLowerCase() === key.toLowerCase(),
		);
		if (!column) return match;
		if (column.colType === "signature")
			return record?.signatures[column.id] ? "[podpis]" : "";
		return displayValue(column, record) || "…";
	});
}

/** Zamienia własną składnię koloru i podkreślenia na HTML zrozumiały dla marked/DOMPurify. */
function preprocessMarkdown(text: string): string {
	return text
		.replace(/\{color:(#[0-9a-fA-F]{3,6})\}/g, '<span data-color="$1">')
		.replace(/\{\/color\}/g, "</span>")
		.replace(/\+\+([^+\n]+)\+\+/g, "<u>$1</u>")
		.replace(/\*\*\s*\*\*/g, "");
}

function markdownHtml(
	text: string,
	columns: Column[],
	record: RecordRow | undefined,
): string {
	const raw = marked.parse(
		preprocessMarkdown(interpolate(text, columns, record)),
		{
			async: false,
			gfm: true,
		},
	) as string;
	const clean = DOMPurify.sanitize(raw, { ADD_ATTR: ["data-color"] });
	// Kolory podmieniamy po sanityzacji, wyłącznie dla zwalidowanego hexa.
	return clean.replace(
		/<span data-color="(#[0-9a-fA-F]{3,6})">/g,
		'<span style="color:$1">',
	);
}

/** Kreator dokumentu: paleta bloków, kartka z drag & drop oraz inspektor właściwości. */
export function TemplateEditor({
	templates,
	columns,
	records,
	toast,
	onTemplatesChanged,
}: TemplateEditorProps) {
	const [selectedId, setSelectedId] = useState<string | null>(
		templates[0]?.id ?? null,
	);
	const [draft, setDraft] = useState<Template | null>(null);
	// Latest draft for the sync effect below, without listing `draft` as a
	// dependency (that would discard edits on every keystroke).
	const draftRef = useRef(draft);
	useEffect(() => {
		draftRef.current = draft;
	}, [draft]);
	const [selectedBlockId, setSelectedBlockId] = useState<string | null>(null);
	const [previewRecordId, setPreviewRecordId] = useState<string>(
		records[0]?.id ?? "",
	);
	const [toDelete, setToDelete] = useState<Template | null>(null);
	const marginFields: { key: keyof PageMargins; label: string }[] = [
		{ key: "topMm", label: "Góra" },
		{ key: "bottomMm", label: "Dół" },
		{ key: "leftMm", label: "Lewo" },
		{ key: "rightMm", label: "Prawo" },
	];
	const [saving, setSaving] = useState(false);
	const [fontFamilies, setFontFamilies] = useState<string[]>([]);
	const [fontUrl, setFontUrl] = useState("");
	const [fontBusy, setFontBusy] = useState(false);
	const editorApiRef = useRef<MarkdownEditorApi | null>(null);
	const sensors = useSensors(
		useSensor(PointerSensor, { activationConstraint: { distance: 6 } }),
	);

	useEffect(() => {
		const template = templates.find((item) => item.id === selectedId);
		if (template) {
			setDraft(structuredClone(template));
			setSelectedBlockId(template.blocks[0]?.id ?? null);
		} else if (draftRef.current === null && templates[0]) {
			setDraft(structuredClone(templates[0]));
			setSelectedId(templates[0].id);
			setSelectedBlockId(templates[0].blocks[0]?.id ?? null);
		}
	}, [selectedId, templates]);

	useEffect(() => {
		if (!previewRecordId && records[0]) setPreviewRecordId(records[0].id);
	}, [records, previewRecordId]);

	useEffect(() => {
		void loadFontFamilies();
	}, []);

	const previewRecord = useMemo(
		() => records.find((record) => record.id === previewRecordId) ?? records[0],
		[records, previewRecordId],
	);
	const selectedBlock =
		draft?.blocks.find((block) => block.id === selectedBlockId) ?? null;
	const signatureColumns = columns.filter(
		(column) => column.colType === "signature",
	);

	function updateDraft(patch: Partial<Template>) {
		setDraft((current) => (current ? { ...current, ...patch } : current));
	}

	async function loadFontFamilies() {
		try {
			setFontFamilies(await api.listFontFamilies());
		} catch (error) {
			toast(String(error), "error");
		}
	}

	async function downloadFont() {
		const url = fontUrl.trim();
		if (!url) return;
		setFontBusy(true);
		try {
			const family = await api.downloadFontFromUrl(url);
			await loadFontFamilies();
			updateDraft({ fontFamily: family });
			setFontUrl("");
			toast(`Pobrano czcionkę „${family}”.`, "success");
		} catch (error) {
			toast(String(error), "error");
		} finally {
			setFontBusy(false);
		}
	}

	function updateBlock(id: string, patch: Partial<Block>) {
		setDraft((current) =>
			current
				? {
						...current,
						blocks: current.blocks.map((block) =>
							block.id === id ? ({ ...block, ...patch } as Block) : block,
						),
					}
				: current,
		);
	}

	function addBlock(kind: BlockKind, columnId: string | null = null) {
		setDraft((current) => {
			if (!current) return current;
			const block = newBlock(kind, columnId);
			const index = selectedBlockId
				? current.blocks.findIndex((item) => item.id === selectedBlockId)
				: -1;
			const blocks = [...current.blocks];
			blocks.splice(index >= 0 ? index + 1 : blocks.length, 0, block);
			setSelectedBlockId(block.id);
			return { ...current, blocks };
		});
	}

	function deleteBlock(id: string) {
		setDraft((current) => {
			if (!current) return current;
			const blocks = current.blocks.filter((block) => block.id !== id);
			if (selectedBlockId === id) setSelectedBlockId(blocks[0]?.id ?? null);
			return { ...current, blocks };
		});
	}

	/** Owija blok w Absolute (pozycjonowanie swobodne), zachowując jego zawartość. */
	function wrapAbsolute(id: string) {
		setDraft((current) => {
			if (!current) return current;
			const index = current.blocks.findIndex((block) => block.id === id);
			const block = current.blocks[index];
			if (!block || block.kind === "absolute") return current;
			const wrapper: Block = {
				kind: "absolute",
				id: makeId(),
				xMm: 10,
				yMm: 10,
				layer: "above",
				child: block,
			};
			const blocks = [...current.blocks];
			blocks[index] = wrapper;
			setSelectedBlockId(wrapper.id);
			return { ...current, blocks };
		});
	}

	/** Odpina Absolute i przywraca jego zawartość do przepływu strony. */
	function unwrapAbsolute(id: string) {
		setDraft((current) => {
			if (!current) return current;
			const index = current.blocks.findIndex((block) => block.id === id);
			const block = current.blocks[index];
			if (!block || block.kind !== "absolute") return current;
			const blocks = [...current.blocks];
			blocks[index] = block.child;
			setSelectedBlockId(block.child.id);
			return { ...current, blocks };
		});
	}

	function insertVariable(key: string) {
		if (selectedBlock?.kind === "markdown" && editorApiRef.current) {
			editorApiRef.current.insertText(`{{${key}}}`);
			return;
		}
		const column = columns.find((item) => item.key === key);
		addBlock("variable", column?.id ?? null);
	}
	function onDragEnd(event: DragEndEvent) {
		const { active, over } = event;
		if (!over || active.id === over.id) return;
		setDraft((current) => {
			if (!current) return current;
			const oldIndex = current.blocks.findIndex(
				(block) => block.id === active.id,
			);
			const newIndex = current.blocks.findIndex(
				(block) => block.id === over.id,
			);
			if (oldIndex < 0 || newIndex < 0) return current;
			return {
				...current,
				blocks: arrayMove(current.blocks, oldIndex, newIndex),
			};
		});
	}

	async function saveTemplate() {
		if (!draft) return;
		setSaving(true);
		try {
			const saved = await api.saveTemplate(draft);
			setSelectedId(saved.id);
			await onTemplatesChanged();
			toast("Szablon został zapisany.", "success");
		} catch (error) {
			toast(String(error), "error");
		} finally {
			setSaving(false);
		}
	}

	async function deleteTemplate() {
		if (!toDelete) return;
		const template = toDelete;
		setToDelete(null);
		try {
			await api.deleteTemplate(template.id);
			setSelectedId(null);
			await onTemplatesChanged();
			toast("Szablon został usunięty.", "success");
		} catch (error) {
			toast(String(error), "error");
		}
	}

	function startNewTemplate() {
		const template: Template = {
			id: "",
			name: "Nowy szablon",
			pageSize: "a4",
			blocks: [newBlock("markdown")],
			margins: { topMm: 18, bottomMm: 18, leftMm: 20, rightMm: 20 },
			fontFamily: null,
			updatedAt: "",
		};
		setDraft(template);
		setSelectedId(null);
		setSelectedBlockId(template.blocks[0]?.id ?? null);
	}

	if (!draft) {
		return (
			<div className="p-6 text-slate-500">
				Brak szablonów. Odczekaj chwilę i spróbuj ponownie.
			</div>
		);
	}

	const paperWidthMm = draft.pageSize === "a4" ? 210 : 148;

	return (
		<div className="flex h-full flex-col gap-3 p-4">
			<div className="flex flex-wrap items-center gap-2">
				<select
					className="field w-64"
					value={selectedId ?? ""}
					onChange={(event) => setSelectedId(event.target.value || null)}
				>
					{selectedId === null && (
						<option value="">Nowy szablon (niezapisany)</option>
					)}
					{templates.map((template) => (
						<option key={template.id} value={template.id}>
							{template.name}
						</option>
					))}
				</select>
				<input
					className="field w-64"
					value={draft.name}
					onChange={(event) => updateDraft({ name: event.target.value })}
					placeholder="Nazwa szablonu"
				/>
				<select
					className="field w-32"
					value={draft.pageSize}
					onChange={(event) =>
						updateDraft({
							pageSize: event.target.value as Template["pageSize"],
						})
					}
				>
					<option value="a4">A4</option>
					<option value="a5">A5</option>
				</select>
				<label className="flex items-center gap-1 text-xs text-slate-500">
					Czcionka
					<select
						className="field w-32"
						value={draft.fontFamily ?? "Noto Sans"}
						onChange={(event) =>
							updateDraft({ fontFamily: event.target.value })
						}
					>
						{(fontFamilies.length > 0 ? fontFamilies : ["Noto Sans"]).map(
							(family) => (
								<option key={family} value={family}>
									{family}
								</option>
							),
						)}
					</select>
				</label>
				<div className="flex items-center gap-1">
					<input
						className="field w-64"
						value={fontUrl}
						onChange={(event) => setFontUrl(event.target.value)}
						placeholder="Wgraj czcionkę z linku Google Fonts"
						title="Link CSS Google Fonts albo bezpośredni URL pliku .ttf/.otf"
					/>
					<button
						className="btn-secondary"
						onClick={() => void downloadFont()}
						disabled={fontBusy || !fontUrl.trim()}
					>
						<Download className="h-4 w-4" />{" "}
						{fontBusy ? "Pobieranie…" : "Pobierz"}
					</button>
				</div>
				<div className="flex items-center gap-1">
					<span className="text-xs text-slate-500">Marginesy:</span>
					{marginFields.map(({ key, label }) => (
						<label
							key={key}
							className="flex items-center gap-1 text-xs text-slate-500"
							title={`Margines ${label.toLowerCase()} (mm)`}
						>
							<span>{label}</span>
							<input
								className="field !w-16 !px-1 !py-0.5 text-xs"
								type="number"
								min={0}
								max={100}
								step={1}
								value={draft.margins[key]}
								onChange={(event) => {
									const parsed = Number(event.target.value);
									updateDraft({
										margins: {
											...draft.margins,
											[key]: Number.isFinite(parsed) ? parsed : 0,
										},
									});
								}}
							/>
						</label>
					))}
				</div>
				<div className="mx-1 h-5 w-px bg-slate-300" />
				<select
					className="field w-64"
					value={previewRecord?.id ?? ""}
					onChange={(event) => setPreviewRecordId(event.target.value)}
				>
					{records.length === 0 && (
						<option value="">Brak wierszy do podglądu</option>
					)}
					{records.map((record) => (
						<option key={record.id} value={record.id}>
							{columns
								.filter((column) => column.colType === "text")
								.map((column) => displayValue(column, record))
								.filter(Boolean)
								.slice(0, 2)
								.join(" ") || record.id.slice(0, 8)}
						</option>
					))}
				</select>
				<div className="ml-auto flex gap-2">
					<button className="btn-secondary" onClick={startNewTemplate}>
						<Plus className="h-4 w-4" /> Nowy
					</button>
					<button
						className="btn-secondary text-red-700 hover:bg-red-50"
						onClick={() => setToDelete(draft)}
						disabled={templates.length <= 1 || !selectedId}
						title={
							templates.length <= 1
								? "Nie można usunąć jedynego szablonu."
								: undefined
						}
					>
						<Trash2 className="h-4 w-4" /> Usuń
					</button>
					<button
						className="btn-primary"
						onClick={saveTemplate}
						disabled={saving}
					>
						<Save className="h-4 w-4" />{" "}
						{saving ? "Zapisywanie…" : "Zapisz szablon"}
					</button>
				</div>
			</div>

			<div className="grid min-h-0 flex-1 grid-cols-[220px_minmax(0,1fr)_300px] gap-3">
				{/* Lewy panel: paleta bloków + zmienne */}
				<aside className="flex flex-col gap-3 overflow-auto rounded-lg border border-slate-200 bg-white p-3">
					<div>
						<p className="label">Bloki</p>
						<div className="flex flex-col gap-1">
							{PALETTE_KINDS.map((kind) => {
								const Icon = KIND_META[kind].icon;
								return (
									<button
										key={kind}
										className="btn-secondary justify-start"
										onClick={() => addBlock(kind)}
									>
										<Icon className="h-4 w-4" />{" "}
										{kind === "columns"
											? `${KIND_META[kind].label} (${DEFAULT_COLUMNS_COUNT})`
											: KIND_META[kind].label}
									</button>
								);
							})}
						</div>
					</div>
					<div>
						<p className="label">Zmienne z tabeli</p>
						<p className="mb-1 text-xs text-slate-500">
							Kliknij, aby wstawić {"{{zmienna}}"} do zaznaczonego bloku
							Markdown.
						</p>
						<div className="flex flex-col gap-1">
							{columns.map((column) => (
								<button
									key={column.id}
									className="flex items-center justify-between rounded-md border border-slate-200 px-2 py-1 text-left text-sm hover:bg-slate-50"
									onClick={() => insertVariable(column.key)}
									title={`{{${column.key}}}`}
								>
									<span className="truncate">{column.label}</span>
									<code className="ml-2 shrink-0 text-[11px] text-slate-400">{`{{${column.key}}}`}</code>
								</button>
							))}
						</div>
					</div>
				</aside>

				{/* Środek: kartka dokumentu z drag & drop */}
				<div className="overflow-auto rounded-lg border border-slate-200 bg-slate-100 p-6">
					<div
						className="mx-auto"
						style={{ maxWidth: paperWidthMm * PX_PER_MM }}
					>
						<Ruler widthMm={paperWidthMm} />
						<div
							className="bg-white ring-1 ring-slate-200 paper-sheet"
							style={{
								position: "relative",
								isolation: "isolate",
								padding: `${draft.margins.topMm}mm ${draft.margins.rightMm}mm ${draft.margins.bottomMm}mm ${draft.margins.leftMm}mm`,
								fontFamily: `"${draft.fontFamily ?? "Noto Sans"}", "Noto Sans", sans-serif`,
								minHeight:
									paperWidthMm *
									PX_PER_MM *
									(draft.pageSize === "a4" ? 297 / 210 : 210 / 148),
							}}
						>
							<DndContext
								sensors={sensors}
								collisionDetection={closestCenter}
								onDragEnd={onDragEnd}
							>
								<SortableContext
									items={draft.blocks.map((block) => block.id)}
									strategy={verticalListSortingStrategy}
								>
									<div className="flex flex-col">
										{draft.blocks.length === 0 && (
											<p className="py-16 text-center text-sm text-slate-400">
												Pusta kartka. Dodaj blok z palety po lewej stronie.
											</p>
										)}
										{draft.blocks.map((block) => (
											<SortableBlock
												key={block.id}
												block={block}
												selected={block.id === selectedBlockId}
												onSelect={() => setSelectedBlockId(block.id)}
												onDelete={() => deleteBlock(block.id)}
											>
												<BlockPreview
													block={block}
													columns={columns}
													record={previewRecord}
												/>
											</SortableBlock>
										))}
									</div>
								</SortableContext>
							</DndContext>
						</div>
					</div>
				</div>

				{/* Prawy panel: inspektor */}
				<aside className="overflow-auto rounded-lg border border-slate-200 bg-white p-3">
					<p className="label">Właściwości bloku</p>
					{selectedBlock ? (
						<Inspector
							block={selectedBlock}
							columns={columns}
							signatureColumns={signatureColumns}
							onChange={(patch) => updateBlock(selectedBlock.id, patch)}
							onDelete={() => deleteBlock(selectedBlock.id)}
							onWrapAbsolute={() => wrapAbsolute(selectedBlock.id)}
							onUnwrapAbsolute={() => unwrapAbsolute(selectedBlock.id)}
							onEditorReady={(api) => {
								editorApiRef.current = api;
							}}
						/>
					) : (
						<p className="text-sm text-slate-500">
							Zaznacz blok na kartce, aby edytować jego właściwości.
						</p>
					)}
				</aside>
			</div>

			{toDelete && (
				<ConfirmDialog
					title="Usunąć szablon?"
					message={`Szablon „${toDelete.name}” zostanie usunięty. Dokumenty już wygenerowane jako PDF pozostaną bez zmian.`}
					confirmLabel="Usuń szablon"
					danger
					onCancel={() => setToDelete(null)}
					onConfirm={deleteTemplate}
				/>
			)}
		</div>
	);
}

/** Podziałka (linijka) nad kartką dokumentu: podziałka co 1/5/10 mm z opisem w cm. */
function Ruler({ widthMm }: { widthMm: number }) {
	const ticks = Array.from(
		{ length: Math.floor(widthMm) + 1 },
		(_, index) => index,
	);
	return (
		<div
			className="relative mb-1 h-6 overflow-hidden rounded-t border border-slate-200 bg-white"
			aria-hidden
		>
			{ticks.map((mm) => {
				const height = mm % 10 === 0 ? 12 : mm % 5 === 0 ? 8 : 4;
				const color =
					mm % 10 === 0 ? "#475569" : mm % 5 === 0 ? "#94a3b8" : "#cbd5e1";
				return (
					<span
						key={mm}
						className="absolute bottom-0 w-px"
						style={{ left: mm * PX_PER_MM, height, background: color }}
					/>
				);
			})}
			{Array.from({ length: Math.floor(widthMm / 20) + 1 }, (_, index) => (
				<span
					key={`label-${index}`}
					className="absolute top-0.5 text-[9px] text-slate-400"
					style={{ left: index * 20 * PX_PER_MM + 2 }}
				>
					{index * 2}
				</span>
			))}
		</div>
	);
}
function SortableBlock({
	block,
	selected,
	onSelect,
	onDelete,
	children,
}: {
	block: Block;
	selected: boolean;
	onSelect: () => void;
	onDelete: () => void;
	children: React.ReactNode;
}) {
	const {
		attributes,
		listeners,
		setNodeRef,
		transform,
		transition,
		isDragging,
	} = useSortable({ id: block.id });
	const style = {
		transform: CSS.Transform.toString(transform),
		transition,
		opacity: isDragging ? 0.5 : 1,
	};
	return (
		<div
			ref={setNodeRef}
			style={style}
			onClick={onSelect}
			className={`group relative my-1 cursor-pointer rounded-md px-2 py-1 ring-1 ring-transparent transition-all hover:ring-slate-300 ${
				selected ? "ring-2 ring-slate-500" : ""
			}`}
		>
			<div className="absolute -left-1 top-1/2 flex -translate-y-1/2 flex-col gap-0.5 opacity-0 transition-opacity group-hover:opacity-100">
				<button
					className="cursor-grab rounded bg-white p-0.5 text-slate-400 shadow ring-1 ring-slate-200"
					{...attributes}
					{...listeners}
					aria-label="Przenieś blok"
				>
					<GripVertical className="h-3.5 w-3.5" />
				</button>
				<button
					className="rounded bg-white p-0.5 text-red-500 shadow ring-1 ring-slate-200"
					onClick={(event) => {
						event.stopPropagation();
						onDelete();
					}}
					aria-label="Usuń blok"
				>
					<Trash2 className="h-3.5 w-3.5" />
				</button>
			</div>
			<span
				className={`pointer-events-none absolute -top-2 right-1 rounded-full bg-white px-2 py-0.5 text-[11px] font-medium text-slate-600 ring-1 ring-slate-200 transition-opacity ${
					selected ? "opacity-100" : "opacity-0 group-hover:opacity-100"
				}`}
			>
				{KIND_META[block.kind].label}
			</span>
			{children}
		</div>
	);
}

function BlockPreview({
	block,
	columns,
	record,
}: {
	block: Block;
	columns: Column[];
	record: RecordRow | undefined;
}) {
	const marginStyle = {
		marginTop: "marginTopMm" in block ? block.marginTopMm * PX_PER_MM : 0,
		marginBottom:
			"marginBottomMm" in block ? block.marginBottomMm * PX_PER_MM : 0,
		marginLeft: "marginLeftMm" in block ? block.marginLeftMm * PX_PER_MM : 0,
		marginRight: "marginRightMm" in block ? block.marginRightMm * PX_PER_MM : 0,
	};
	const columnById = (id: string | null) =>
		columns.find((column) => column.id === id);

	switch (block.kind) {
		case "markdown":
			return (
				<div
					className="md-preview text-slate-900"
					style={{
						...marginStyle,
						textAlign: block.align,
						fontSize: block.fontSizePt * 1.333,
						color: block.color ?? undefined,
						lineHeight: block.lineHeight ?? 1,
					}}
					dangerouslySetInnerHTML={{
						__html: markdownHtml(
							block.text || "*Pusty blok tekstowy*",
							columns,
							record,
						),
					}}
				/>
			);
		case "variable": {
			const column = columnById(block.columnId);
			return (
				<div
					style={{
						...marginStyle,
						textAlign: block.align,
						fontSize: block.fontSizePt * 1.333,
					}}
					className="text-slate-900"
				>
					{block.label}
					<strong>{column ? displayValue(column, record) || "…" : "…"}</strong>
				</div>
			);
		}
		case "signature": {
			const column = columnById(block.columnId);
			const signature = column ? record?.signatures[column.id] : undefined;
			return (
				<div style={{ ...marginStyle, textAlign: block.align }}>
					<div
						className="inline-flex flex-col items-center"
						style={{ width: block.widthMm * PX_PER_MM }}
					>
						{signature ? (
							<img
								src={signature.dataUrl}
								alt="Podpis"
								className="h-16 w-full object-contain"
							/>
						) : (
							<div className="h-12 w-full border-b border-dotted border-slate-500" />
						)}
						{block.caption && (
							<span className="mt-1 text-[11px] text-slate-500">
								{block.caption}
							</span>
						)}
					</div>
				</div>
			);
		}
		case "spacer":
			return (
				<div
					className="flex items-center justify-center rounded border border-transparent text-[11px] text-transparent transition-colors hover:border-dashed hover:border-slate-300 hover:text-slate-400"
					style={{ height: Math.max(block.heightMm * PX_PER_MM, 12) }}
				>
					odstęp {block.heightMm} mm
				</div>
			);
		case "separator":
			return <hr style={marginStyle} className="border-slate-300" />;
		case "table": {
			const rows = block.rows;
			if (rows.length === 0) return null;
			const columnCount = Math.max(1, ...rows.map((row) => row.length));
			const widths = block.columnWidthsMm;
			const totalWidth = widths
				.slice(0, columnCount)
				.reduce((sum, width) => sum + width, 0);
			const useWidths = widths.length >= columnCount && totalWidth > 0;
			const cellStyle = (
				isHeader: boolean,
				rowIndex: number,
			): React.CSSProperties => ({
				border: `${block.borderWidthPt}pt solid ${block.borderColor ?? "#94a3b8"}`,
				padding: block.cellPaddingPt * 1.333,
				fontSize: block.fontSizePt * 1.333,
				verticalAlign: "top",
				fontWeight: isHeader ? 600 : 400,
				background: isHeader
					? (block.headerBackground ?? undefined)
					: block.striped && rowIndex % 2 === 0
						? "#f8fafc"
						: undefined,
			});
			return (
				<div style={{ ...marginStyle, textAlign: block.align }}>
					<table style={{ borderCollapse: "collapse", width: "100%" }}>
						{useWidths && (
							<colgroup>
								{Array.from({ length: columnCount }, (_, index) => (
									<col
										key={index}
										style={{
											width: `${(widths[index] / totalWidth) * 100}%`,
										}}
									/>
								))}
							</colgroup>
						)}
						<tbody>
							{rows.map((row, rowIndex) => (
								<tr key={rowIndex}>
									{Array.from({ length: columnCount }, (_, colIndex) => (
										<td
											key={colIndex}
											style={cellStyle(rowIndex === 0, rowIndex)}
											dangerouslySetInnerHTML={{
												__html: markdownHtml(
													row[colIndex] ?? "",
													columns,
													record,
												),
											}}
										/>
									))}
								</tr>
							))}
						</tbody>
					</table>
				</div>
			);
		}
		case "image":
			return (
				<div style={{ ...marginStyle, textAlign: block.align }}>
					{block.source ? (
						<img
							src={block.source}
							alt="Obraz w szablonie"
							style={{
								display: "inline-block",
								maxWidth: "100%",
								width: block.widthMm * PX_PER_MM,
								height:
									!block.keepAspect && block.heightMm !== null
										? block.heightMm * PX_PER_MM
										: undefined,
							}}
						/>
					) : (
						<div
							className="inline-flex items-center justify-center rounded border border-dashed border-slate-300 text-[11px] text-slate-400"
							style={{ width: block.widthMm * PX_PER_MM, height: 48 }}
						>
							Wybierz obraz w inspektorze
						</div>
					)}
				</div>
			);
		case "absolute":
			return (
				<div
					style={{
						position: "absolute",
						left: block.xMm * PX_PER_MM,
						top: block.yMm * PX_PER_MM,
						width: "100%",
						pointerEvents: "none",
						// Warstwa: pod treścią (ujemny z-index) albo nad nią.
						zIndex: block.layer === "above" ? 30 : -1,
					}}
				>
					<BlockPreview block={block.child} columns={columns} record={record} />
				</div>
			);
		case "columns2": {
			const left = columnById(block.leftColumnId);
			const right = columnById(block.rightColumnId);
			const renderSide = (column: Column | undefined, caption: string) => (
				<div>
					{caption && (
						<div className="text-[11px] text-slate-500">{caption}</div>
					)}
					{column?.colType === "signature" ? (
						record?.signatures[column.id] ? (
							<img
								src={record.signatures[column.id].dataUrl}
								alt="Podpis"
								className="h-12 max-w-full object-contain"
							/>
						) : (
							<div className="mt-4 w-32 border-b border-dotted border-slate-500" />
						)
					) : (
						<div className="text-slate-900">
							{column ? displayValue(column, record) || "…" : "…"}
						</div>
					)}
				</div>
			);
			return (
				<div
					style={{
						...marginStyle,
						fontSize: block.fontSizePt * 1.333,
						textAlign: block.align,
					}}
					className="grid grid-cols-2 gap-4"
				>
					{renderSide(left, block.leftCaption)}
					{renderSide(right, block.rightCaption)}
				</div>
			);
		}
		case "columns": {
			const slots = block.columns.slice(0, MAX_COLUMNS_COUNT);
			return (
				<div
					style={{
						...marginStyle,
						fontSize: block.fontSizePt * 1.333,
						textAlign: block.align,
						gap: block.gapMm * PX_PER_MM,
						gridTemplateColumns: `repeat(${Math.max(1, slots.length)}, minmax(0, 1fr))`,
					}}
					className="grid"
				>
					{slots.map((slot, index) => {
						const column = columnById(slot.columnId);
						return (
							<div key={index}>
								{slot.caption && (
									<div className="text-[11px] text-slate-500">
										{slot.caption}
									</div>
								)}
								{column?.colType === "signature" ? (
									record?.signatures[column.id] ? (
										<img
											src={record.signatures[column.id].dataUrl}
											alt="Podpis"
											className="h-12 max-w-full object-contain"
										/>
									) : (
										<div className="mt-4 border-b border-dotted border-slate-500" />
									)
								) : (
									<div className="text-slate-900">
										{column ? displayValue(column, record) || "…" : "…"}
									</div>
								)}
							</div>
						);
					})}
				</div>
			);
		}
	}
}

/** Edytor bloku tabeli: siatka komórek, wymiary i style. */
function TableBlockEditor({
	block,
	onChange,
}: {
	block: TableBlock;
	onChange: (patch: Partial<TableBlock>) => void;
}) {
	const rows = block.rows.length > 0 ? block.rows : [[""]];
	const columnCount = Math.max(1, ...rows.map((row) => row.length));
	const [widthsRaw, setWidthsRaw] = useState<string[]>([]);

	useEffect(() => {
		setWidthsRaw(
			Array.from({ length: columnCount }, (_, index) => {
				const width = block.columnWidthsMm[index];
				return width ? String(width) : "";
			}),
		);
		// Szerokości lokalne resetujemy tylko przy zmianie bloku lub liczby kolumn.
		// eslint-disable-next-line react-hooks/exhaustive-deps
	}, [block.id, columnCount]);

	const normalize = (row: string[]) =>
		Array.from({ length: columnCount }, (_, index) => row[index] ?? "");

	function setCell(rowIndex: number, columnIndex: number, value: string) {
		onChange({
			rows: rows.map((row, r) =>
				normalize(row).map((cell, c) =>
					r === rowIndex && c === columnIndex ? value : cell,
				),
			),
		});
	}

	function setWidth(columnIndex: number, raw: string) {
		const next = Array.from({ length: columnCount }, (_, index) =>
			index === columnIndex ? raw : (widthsRaw[index] ?? ""),
		);
		setWidthsRaw(next);
		const numbers = next.map((value) => Number(value));
		// Backend respektuje szerokości tylko gdy podano wszystkie kolumny.
		onChange({
			columnWidthsMm: numbers.every((value) => value > 0) ? numbers : [],
		});
	}

	function addColumn() {
		onChange({ rows: rows.map((row) => [...normalize(row), ""]) });
	}

	function removeColumn() {
		if (columnCount <= 1) return;
		onChange({ rows: rows.map((row) => normalize(row).slice(0, -1)) });
	}

	function addRow() {
		onChange({
			rows: [...rows.map(normalize), Array(columnCount).fill("")],
		});
	}

	function removeRow() {
		if (rows.length <= 1) return;
		onChange({ rows: rows.slice(0, -1) });
	}

	const gridStyle = {
		gridTemplateColumns: `repeat(${columnCount}, minmax(0, 1fr))`,
	};

	return (
		<>
			<div>
				<span className="label">Komórki (1. wiersz = nagłówek)</span>
				<div className="grid gap-1" style={gridStyle}>
					{rows.map((row, rowIndex) =>
						Array.from({ length: columnCount }, (_, columnIndex) => (
							<input
								key={`${rowIndex}-${columnIndex}`}
								className={`field !px-1 !py-0.5 text-xs ${rowIndex === 0 ? "font-semibold" : ""}`}
								value={row[columnIndex] ?? ""}
								placeholder={
									rowIndex === 0 ? `Nagłówek ${columnIndex + 1}` : undefined
								}
								title={
									rowIndex === 0
										? "Nagłówek"
										: `Wiersz ${rowIndex}, kolumna ${columnIndex + 1}`
								}
								onChange={(event) =>
									setCell(rowIndex, columnIndex, event.target.value)
								}
							/>
						)),
					)}
				</div>
				<div className="mt-1 flex flex-wrap gap-1">
					<button
						className="btn-secondary !px-2 !py-0.5 text-xs"
						onClick={addColumn}
					>
						+ kolumna
					</button>
					<button
						className="btn-secondary !px-2 !py-0.5 text-xs"
						onClick={removeColumn}
						disabled={columnCount <= 1}
					>
						- kolumna
					</button>
					<button
						className="btn-secondary !px-2 !py-0.5 text-xs"
						onClick={addRow}
					>
						+ wiersz
					</button>
					<button
						className="btn-secondary !px-2 !py-0.5 text-xs"
						onClick={removeRow}
						disabled={rows.length <= 1}
					>
						- wiersz
					</button>
				</div>
			</div>

			<div>
				<span className="label">Szerokości kolumn (mm, puste = równe)</span>
				<div className="grid gap-1" style={gridStyle}>
					{Array.from({ length: columnCount }, (_, index) => (
						<input
							key={index}
							className="field !px-1 !py-0.5 text-xs"
							type="number"
							min={0}
							step={1}
							placeholder="auto"
							value={widthsRaw[index] ?? ""}
							onChange={(event) => setWidth(index, event.target.value)}
						/>
					))}
				</div>
			</div>

			<div>
				<span className="label">Tło nagłówka</span>
				<div className="flex items-center gap-2">
					<input
						type="color"
						className="h-8 w-12 cursor-pointer rounded border border-slate-200 bg-white"
						value={block.headerBackground ?? "#ffffff"}
						onChange={(event) =>
							onChange({ headerBackground: event.target.value })
						}
					/>
					<button
						className="btn-secondary !px-2 !py-0.5 text-xs"
						onClick={() => onChange({ headerBackground: null })}
					>
						Wyczyść
					</button>
				</div>
			</div>

			<div>
				<span className="label">Kolor obramowania</span>
				<div className="flex items-center gap-2">
					<input
						type="color"
						className="h-8 w-12 cursor-pointer rounded border border-slate-200 bg-white"
						value={block.borderColor ?? "#94a3b8"}
						onChange={(event) => onChange({ borderColor: event.target.value })}
					/>
					<button
						className="btn-secondary !px-2 !py-0.5 text-xs"
						onClick={() => onChange({ borderColor: null })}
					>
						Domyślny
					</button>
				</div>
			</div>

			<div className="grid grid-cols-2 gap-2">
				<NumberField
					label="Grubość (pt)"
					value={block.borderWidthPt}
					min={0}
					max={8}
					step={0.5}
					onChange={(value) => onChange({ borderWidthPt: value })}
				/>
				<NumberField
					label="Padding (pt)"
					value={block.cellPaddingPt}
					min={0}
					max={30}
					step={1}
					onChange={(value) => onChange({ cellPaddingPt: value })}
				/>
			</div>

			<NumberField
				label="Rozmiar fontu (pt)"
				value={block.fontSizePt}
				min={6}
				max={48}
				step={0.5}
				onChange={(value) => onChange({ fontSizePt: value })}
			/>

			<label className="flex items-center gap-2 text-sm text-slate-700">
				<input
					type="checkbox"
					checked={block.striped}
					onChange={(event) => onChange({ striped: event.target.checked })}
				/>
				Paskowanie wierszy
			</label>
		</>
	);
}

/** Edytor bloku obrazu: wybór pliku przez systemowy dialog i podstawowe wymiary. */
function ImageBlockEditor({
	block,
	onChange,
}: {
	block: ImageBlock;
	onChange: (patch: Partial<ImageBlock>) => void;
}) {
	const [error, setError] = useState<string | null>(null);

	async function chooseImage() {
		setError(null);
		try {
			const selected = await open({
				multiple: false,
				directory: false,
				filters: [{ name: "Obrazy", extensions: ["png", "jpg", "jpeg"] }],
			});
			if (typeof selected !== "string") return;
			const dataUrl = await api.readImageDataUrl(selected);
			onChange({ source: dataUrl });
		} catch (err) {
			setError(String(err));
		}
	}

	return (
		<>
			<button className="btn-secondary" onClick={chooseImage}>
				<ImageIcon className="h-4 w-4" /> Wybierz obraz…
			</button>
			{error && <p className="text-xs text-red-600">{error}</p>}
			{block.source ? (
				<img
					src={block.source}
					alt="Podgląd obrazu"
					className="max-h-32 w-auto max-w-full self-start rounded border border-slate-200 object-contain"
				/>
			) : (
				<p className="text-xs text-slate-500">
					Nie wybrano obrazu (PNG/JPEG, do 5 MB).
				</p>
			)}
			<div className="grid grid-cols-2 gap-2">
				<NumberField
					label="Szerokość (mm)"
					value={block.widthMm}
					min={5}
					max={200}
					step={1}
					onChange={(value) => onChange({ widthMm: value })}
				/>
				<div>
					<span className="label">Wysokość (mm)</span>
					<input
						className="field"
						type="number"
						min={5}
						max={300}
						step={1}
						placeholder="auto"
						value={block.heightMm ?? ""}
						onChange={(event) =>
							onChange({
								heightMm:
									event.target.value === "" ? null : Number(event.target.value),
							})
						}
					/>
				</div>
			</div>
			<label className="flex items-center gap-2 text-sm text-slate-700">
				<input
					type="checkbox"
					checked={block.keepAspect}
					onChange={(event) => onChange({ keepAspect: event.target.checked })}
				/>
				Zachowaj proporcje
			</label>
		</>
	);
}

/** Edytor układu N kolumn: lista slotów, odstęp i rozmiar fontu. */
function ColumnsBlockEditor({
	block,
	columns,
	onChange,
}: {
	block: ColumnsBlock;
	columns: Column[];
	onChange: (patch: Partial<ColumnsBlock>) => void;
}) {
	const slots = block.columns;

	function updateSlot(index: number, patch: Partial<ColumnSlot>) {
		onChange({
			columns: slots.map((slot, i) =>
				i === index ? { ...slot, ...patch } : slot,
			),
		});
	}

	function removeSlot(index: number) {
		if (slots.length <= 1) return;
		onChange({ columns: slots.filter((_, i) => i !== index) });
	}

	function addSlot() {
		if (slots.length >= MAX_COLUMNS_COUNT) return;
		onChange({ columns: [...slots, { columnId: null, caption: "" }] });
	}

	return (
		<>
			<div>
				<span className="label">
					Kolumny ({slots.length}/{MAX_COLUMNS_COUNT})
				</span>
				<div className="flex flex-col gap-2">
					{slots.map((slot, index) => (
						<div key={index} className="rounded-md border border-slate-200 p-2">
							<div className="mb-1 flex items-center justify-between">
								<span className="text-xs font-medium text-slate-500">
									Kolumna {index + 1}
								</span>
								<button
									className="btn-ghost !p-1 text-red-600 hover:bg-red-50"
									onClick={() => removeSlot(index)}
									disabled={slots.length <= 1}
									aria-label={`Usuń kolumnę ${index + 1}`}
								>
									<Trash2 className="h-3.5 w-3.5" />
								</button>
							</div>
							<div className="flex flex-col gap-2">
								<ColumnSelect
									label="Kolumna"
									columns={columns}
									value={slot.columnId}
									onChange={(value) => updateSlot(index, { columnId: value })}
								/>
								<TextField
									label="Podpis"
									value={slot.caption}
									onChange={(value) => updateSlot(index, { caption: value })}
									placeholder="np. Data wydania"
								/>
							</div>
						</div>
					))}
				</div>
				<button
					className="btn-secondary mt-2 w-full justify-center"
					onClick={addSlot}
					disabled={slots.length >= MAX_COLUMNS_COUNT}
				>
					<Plus className="h-4 w-4" /> Dodaj kolumnę
				</button>
			</div>
			<div className="grid grid-cols-2 gap-2">
				<NumberField
					label="Odstęp (mm)"
					value={block.gapMm}
					min={0}
					max={60}
					step={1}
					onChange={(value) => onChange({ gapMm: value })}
				/>
				<NumberField
					label="Rozmiar fontu (pt)"
					value={block.fontSizePt}
					min={6}
					max={36}
					step={0.5}
					onChange={(value) => onChange({ fontSizePt: value })}
				/>
			</div>
		</>
	);
}

function Inspector({
	block,
	columns,
	signatureColumns,
	onChange,
	onDelete,
	onWrapAbsolute,
	onUnwrapAbsolute,
	onEditorReady,
	embedded = false,
}: {
	block: Block;
	columns: Column[];
	signatureColumns: Column[];
	onChange: (patch: Partial<Block>) => void;
	onDelete: () => void;
	onWrapAbsolute?: () => void;
	onUnwrapAbsolute?: () => void;
	onEditorReady: (api: MarkdownEditorApi) => void;
	/** Właściwości bloku zagnieżdżonego (bez nagłówka i akcji usuwania). */
	embedded?: boolean;
}) {
	return (
		<div className="flex flex-col gap-3">
			{!embedded && (
				<div className="flex items-center justify-between">
					<span className="rounded-full bg-slate-100 px-2 py-0.5 text-xs font-medium text-slate-600">
						{KIND_META[block.kind].label}
					</span>
					<button
						className="btn-ghost !p-1 text-red-600 hover:bg-red-50"
						onClick={onDelete}
						aria-label="Usuń blok"
					>
						<Trash2 className="h-4 w-4" />
					</button>
				</div>
			)}

			{block.kind === "markdown" && (
				<RichMarkdownEditor
					key={block.id}
					value={block.text}
					onChange={(text) => onChange({ text })}
					onReady={onEditorReady}
				/>
			)}
			{block.kind === "variable" && (
				<>
					<ColumnSelect
						label="Kolumna"
						columns={columns}
						value={block.columnId}
						onChange={(value) => onChange({ columnId: value })}
					/>
					<TextField
						label="Etykieta przed wartością"
						value={block.label}
						onChange={(value) => onChange({ label: value })}
						placeholder="np. Ilość: "
					/>
					<NumberField
						label="Rozmiar fontu (pt)"
						value={block.fontSizePt}
						min={6}
						max={48}
						step={0.5}
						onChange={(value) => onChange({ fontSizePt: value })}
					/>
				</>
			)}

			{block.kind === "signature" && (
				<>
					<ColumnSelect
						label="Kolumna podpisu"
						columns={signatureColumns}
						value={block.columnId}
						onChange={(value) => onChange({ columnId: value })}
					/>
					<TextField
						label="Podpis pod linią"
						value={block.caption}
						onChange={(value) => onChange({ caption: value })}
						placeholder="np. Podpis odbiorcy"
					/>
					<NumberField
						label="Szerokość (mm)"
						value={block.widthMm}
						min={15}
						max={160}
						step={1}
						onChange={(value) => onChange({ widthMm: value })}
					/>
				</>
			)}

			{block.kind === "spacer" && (
				<NumberField
					label="Wysokość odstępu (mm)"
					value={block.heightMm}
					min={0}
					max={250}
					step={1}
					onChange={(value) => onChange({ heightMm: value })}
				/>
			)}

			{block.kind === "columns2" && (
				<>
					<ColumnSelect
						label="Lewa kolumna"
						columns={columns}
						value={block.leftColumnId}
						onChange={(value) => onChange({ leftColumnId: value })}
					/>
					<TextField
						label="Podpis lewej"
						value={block.leftCaption}
						onChange={(value) => onChange({ leftCaption: value })}
					/>
					<ColumnSelect
						label="Prawa kolumna"
						columns={columns}
						value={block.rightColumnId}
						onChange={(value) => onChange({ rightColumnId: value })}
					/>
					<TextField
						label="Podpis prawej"
						value={block.rightCaption}
						onChange={(value) => onChange({ rightCaption: value })}
					/>
					<NumberField
						label="Rozmiar fontu (pt)"
						value={block.fontSizePt}
						min={6}
						max={36}
						step={0.5}
						onChange={(value) => onChange({ fontSizePt: value })}
					/>
				</>
			)}

			{block.kind === "columns" && (
				<ColumnsBlockEditor
					block={block}
					columns={columns}
					onChange={onChange}
				/>
			)}

			{block.kind === "table" && (
				<TableBlockEditor block={block} onChange={onChange} />
			)}

			{block.kind === "image" && (
				<ImageBlockEditor block={block} onChange={onChange} />
			)}

			{block.kind === "absolute" && (
				<>
					<div className="grid grid-cols-2 gap-2">
						<NumberField
							label="X (mm)"
							value={block.xMm}
							min={-500}
							max={500}
							step={1}
							onChange={(value) => onChange({ xMm: value })}
						/>
						<NumberField
							label="Y (mm)"
							value={block.yMm}
							min={-500}
							max={500}
							step={1}
							onChange={(value) => onChange({ yMm: value })}
						/>
					</div>
					<div>
						<span className="label">Warstwa</span>
						<select
							className="field"
							value={block.layer}
							onChange={(event) =>
								onChange({ layer: event.target.value as Layer })
							}
						>
							<option value="above">Nad tekstem</option>
							<option value="below">Pod tekstem</option>
						</select>
					</div>
					<button className="btn-secondary" onClick={onUnwrapAbsolute}>
						Przywróć do przepływu
					</button>
					<div className="rounded-md border border-slate-200 bg-slate-50 p-2">
						<p className="label">Zawartość elementu</p>
						<Inspector
							embedded
							block={block.child}
							columns={columns}
							signatureColumns={signatureColumns}
							onChange={(patch) =>
								onChange({
									child: { ...block.child, ...patch } as Block,
								})
							}
							onDelete={() => undefined}
							onEditorReady={onEditorReady}
						/>
					</div>
				</>
			)}

			{"align" in block && (
				<div>
					<span className="label">Wyrównanie</span>
					<div className="flex gap-1">
						{(["left", "center", "right", "justify"] as Align[]).map(
							(align) => (
								<button
									key={align}
									className={`flex-1 rounded-md border px-2 py-1 text-xs ${
										block.align === align
											? "border-slate-500 bg-slate-900 text-white"
											: "border-slate-200 bg-white text-slate-600 hover:bg-slate-50"
									}`}
									onClick={() => onChange({ align })}
								>
									{align === "left"
										? "Lewo"
										: align === "center"
											? "Środek"
											: align === "right"
												? "Prawo"
												: "Justuj"}
								</button>
							),
						)}
					</div>
				</div>
			)}

			{"marginTopMm" in block && (
				<div className="grid grid-cols-2 gap-2">
					<NumberField
						label="Margines górny (mm)"
						value={block.marginTopMm}
						min={0}
						max={80}
						step={1}
						onChange={(value) => onChange({ marginTopMm: value })}
					/>
					<NumberField
						label="Margines dolny (mm)"
						value={block.marginBottomMm}
						min={0}
						max={80}
						step={1}
						onChange={(value) => onChange({ marginBottomMm: value })}
					/>
					{"marginLeftMm" in block && (
						<>
							<NumberField
								label="Margines lewy (mm)"
								value={block.marginLeftMm}
								min={0}
								max={80}
								step={1}
								onChange={(value) => onChange({ marginLeftMm: value })}
							/>
							<NumberField
								label="Margines prawy (mm)"
								value={block.marginRightMm}
								min={0}
								max={80}
								step={1}
								onChange={(value) => onChange({ marginRightMm: value })}
							/>
						</>
					)}
				</div>
			)}

			{!embedded && block.kind !== "absolute" && onWrapAbsolute && (
				<button className="btn-secondary" onClick={onWrapAbsolute}>
					Pozycjonuj absolutnie
				</button>
			)}
		</div>
	);
}

function TextField({
	label,
	value,
	onChange,
	placeholder,
}: {
	label: string;
	value: string;
	onChange: (value: string) => void;
	placeholder?: string;
}) {
	return (
		<div>
			<span className="label">{label}</span>
			<input
				className="field"
				value={value}
				onChange={(event) => onChange(event.target.value)}
				placeholder={placeholder}
			/>
		</div>
	);
}

function NumberField({
	label,
	value,
	min,
	max,
	step,
	onChange,
}: {
	label: string;
	value: number;
	min: number;
	max: number;
	step: number;
	onChange: (value: number) => void;
}) {
	const [raw, setRaw] = useState(String(value));
	const focused = useRef(false);

	useEffect(() => {
		if (!focused.current) setRaw(String(value));
	}, [value]);

	function commitRaw(rawValue: string) {
		const parsed = Number(rawValue);
		if (rawValue.trim() === "" || !Number.isFinite(parsed)) {
			setRaw(String(value));
			return;
		}
		const clamped = Math.min(max, Math.max(min, parsed));
		setRaw(String(clamped));
		if (clamped !== value) onChange(clamped);
	}

	return (
		<div>
			<span className="label">{label}</span>
			<input
				className="field"
				type="number"
				value={raw}
				min={min}
				max={max}
				step={step}
				onFocus={() => {
					focused.current = true;
				}}
				onChange={(event) => {
					const next = event.target.value;
					setRaw(next);
					const parsed = Number(next);
					if (
						next.trim() !== "" &&
						Number.isFinite(parsed) &&
						parsed >= min &&
						parsed <= max
					) {
						onChange(parsed);
					}
				}}
				onBlur={(event) => {
					focused.current = false;
					commitRaw(event.target.value);
				}}
			/>
		</div>
	);
}

function ColumnSelect({
	label,
	columns,
	value,
	onChange,
}: {
	label: string;
	columns: Column[];
	value: string | null;
	onChange: (value: string | null) => void;
}) {
	return (
		<div>
			<span className="label">{label}</span>
			<select
				className="field"
				value={value ?? ""}
				onChange={(event) => onChange(event.target.value || null)}
			>
				<option value="">— wybierz kolumnę —</option>
				{columns.map((column) => (
					<option key={column.id} value={column.id}>
						{column.label} ({column.key})
					</option>
				))}
			</select>
		</div>
	);
}
