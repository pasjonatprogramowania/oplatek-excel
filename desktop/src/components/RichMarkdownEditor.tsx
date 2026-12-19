import { useEffect } from "react";
import { EditorContent, useEditor } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import { Underline } from "@tiptap/extension-underline";
import { Placeholder } from "@tiptap/extension-placeholder";
import { Markdown } from "@tiptap/markdown";
import { TableKit } from "@tiptap/extension-table";
import {
	Bold,
	Code,
	Heading1,
	Heading2,
	Italic,
	List,
	ListOrdered,
	Minus,
	Strikethrough,
	Table as TableIcon,
	Underline as UnderlineIcon,
} from "lucide-react";

/** Imperatywne API edytora dla palety zmiennych. */
export interface MarkdownEditorApi {
	insertText: (text: string) => void;
}

interface RichMarkdownEditorProps {
	value: string;
	onChange: (value: string) => void;
	onReady?: (api: MarkdownEditorApi) => void;
	placeholder?: string;
}

/**
 * Edytor w stylu Notion (TipTap): formatowanie przez przyciski i skróty klawiaturowe,
 * pod spodem nadal zapisywany jest Markdown zgodny z generatorem PDF.
 */
export function RichMarkdownEditor({
	value,
	onChange,
	onReady,
	placeholder,
}: RichMarkdownEditorProps) {
	const editor = useEditor({
		extensions: [
			StarterKit,
			Underline,
			Placeholder.configure({
				placeholder:
					placeholder ??
					"Pisz zwykłym tekstem. „# ” daje nagłówek, „- ” listę, a przycisk B pogrubia zaznaczenie.",
			}),
			Markdown,
			TableKit.configure({ table: { resizable: false } }),
		],
		content: value,
		contentType: "markdown",
		shouldRerenderOnTransaction: true,
		onUpdate: ({ editor: instance }) => onChange(instance.getMarkdown()),
	});

	useEffect(() => {
		if (!editor) return;
		onReady?.({
			insertText: (text: string) => {
				editor.chain().focus().insertContent(text).run();
			},
		});
	}, [editor, onReady]);

	if (!editor) {
		return null;
	}

	const buttons: Array<{
		title: string;
		icon: typeof Bold;
		active: boolean;
		run: () => void;
	}> = [
		{
			title: "Pogrubienie (Ctrl+B)",
			icon: Bold,
			active: editor.isActive("bold"),
			run: () => editor.chain().focus().toggleBold().run(),
		},
		{
			title: "Kursywa (Ctrl+I)",
			icon: Italic,
			active: editor.isActive("italic"),
			run: () => editor.chain().focus().toggleItalic().run(),
		},
		{
			title: "Podkreślenie (Ctrl+U)",
			icon: UnderlineIcon,
			active: editor.isActive("underline"),
			run: () => editor.chain().focus().toggleUnderline().run(),
		},
		{
			title: "Przekreślenie",
			icon: Strikethrough,
			active: editor.isActive("strike"),
			run: () => editor.chain().focus().toggleStrike().run(),
		},
		{
			title: "Nagłówek 1",
			icon: Heading1,
			active: editor.isActive("heading", { level: 1 }),
			run: () => editor.chain().focus().toggleHeading({ level: 1 }).run(),
		},
		{
			title: "Nagłówek 2",
			icon: Heading2,
			active: editor.isActive("heading", { level: 2 }),
			run: () => editor.chain().focus().toggleHeading({ level: 2 }).run(),
		},
		{
			title: "Lista punktowana",
			icon: List,
			active: editor.isActive("bulletList"),
			run: () => editor.chain().focus().toggleBulletList().run(),
		},
		{
			title: "Lista numerowana",
			icon: ListOrdered,
			active: editor.isActive("orderedList"),
			run: () => editor.chain().focus().toggleOrderedList().run(),
		},
		{
			title: "Tabela",
			icon: TableIcon,
			active: editor.isActive("table"),
			run: () =>
				editor
					.chain()
					.focus()
					.insertTable({ rows: 3, cols: 2, withHeaderRow: true })
					.run(),
		},
		{
			title: "Linia pozioma",
			icon: Minus,
			active: false,
			run: () => editor.chain().focus().setHorizontalRule().run(),
		},
		{
			title: "Kod inline",
			icon: Code,
			active: editor.isActive("code"),
			run: () => editor.chain().focus().toggleCode().run(),
		},
	];

	return (
		<div className="notion-editor">
			<div className="mb-1 flex flex-wrap gap-1">
				{buttons.map(({ title, icon: Icon, active, run }) => (
					<button
						key={title}
						type="button"
						title={title}
						onClick={run}
						className={`rounded border p-1.5 transition-colors ${
							active
								? "border-slate-500 bg-slate-900 text-white"
								: "border-slate-200 bg-white text-slate-600 hover:bg-slate-50 hover:text-slate-900"
						}`}
					>
						<Icon className="h-3.5 w-3.5" />
					</button>
				))}
			</div>
			<EditorContent
				editor={editor}
				className="notion-surface rounded-md px-1 py-1"
			/>
		</div>
	);
}
