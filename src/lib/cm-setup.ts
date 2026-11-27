import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands';
import { bracketMatching, indentOnInput, LanguageDescription, HighlightStyle, syntaxHighlighting, type LanguageSupport } from '@codemirror/language';
import { languages } from '@codemirror/language-data';
import { gotoLine, search, searchKeymap } from '@codemirror/search';
import { EditorState, Prec, StateEffect, StateField, type Extension } from '@codemirror/state';
import {
	Decoration,
	EditorView,
	GutterMarker,
	gutter,
	highlightActiveLine,
	keymap,
	lineNumbers,
	type DecorationSet
} from '@codemirror/view';
import { tags as t } from '@lezer/highlight';
import { gutterSelect, textSelectionToLines } from './selection';

export type ViewerOpts = {
	onGutterSelect: (range: [number, number]) => void;
	sent: () => [number, number][];
	onTextSelect?: (range: [number, number] | null) => void;
};

/** Dispatch after the `sent` ranges change so the gutter redraws. */
export const sentChanged = StateEffect.define<null>();
/** Highlights the chosen line range (1-based, inclusive); null clears it. */
export const setSelectedLines = StateEffect.define<[number, number] | null>();

class SentMarker extends GutterMarker {
	toDOM() {
		const el = document.createElement('span');
		el.className = 'cm-sent-dot';
		el.title = 'Terkirim';
		return el;
	}
}
const sentMarker = new SentMarker();

const selectedLines = StateField.define<DecorationSet>({
	create: () => Decoration.none,
	update(deco, tr) {
		deco = deco.map(tr.changes);
		for (const e of tr.effects) {
			if (!e.is(setSelectedLines)) continue;
			if (!e.value) return Decoration.none;
			const n = tr.state.doc.lines;
			const from = Math.min(Math.max(e.value[0], 1), n);
			const to = Math.min(Math.max(e.value[1], from), n);
			const marks = [];
			for (let l = from; l <= to; l++) marks.push(Decoration.line({ class: 'cm-picked-line' }).range(tr.state.doc.line(l).from));
			return Decoration.set(marks);
		}
		return deco;
	},
	provide: (f) => EditorView.decorations.from(f)
});

const theme = EditorView.theme(
	{
		'&': { height: '100%', backgroundColor: 'var(--bg)', color: 'var(--text)', fontSize: 'calc(12.5px * var(--viewer-zoom, 1))' },
		'.cm-scroller': { fontFamily: 'var(--mono)', lineHeight: '1.5', overflow: 'auto' },
		'.cm-content': { caretColor: 'transparent' },
		'.cm-gutters': { backgroundColor: 'var(--chrome)', color: 'var(--dim)', border: 'none', borderRight: '1px solid var(--line)' },
		'.cm-lineNumbers .cm-gutterElement': { cursor: 'pointer', padding: '0 8px 0 10px' },
		'.cm-activeLine': { backgroundColor: 'rgba(255,255,255,0.04)' },
		'.cm-activeLineGutter': { backgroundColor: 'transparent', color: 'var(--text)' },
		'.cm-picked-line': { backgroundColor: 'rgba(106,168,240,0.16)' },
		'.cm-selectionBackground, &.cm-focused .cm-selectionBackground, ::selection': { backgroundColor: 'rgba(106,168,240,0.35)' },
		'.cm-sent-gutter': { width: '8px' },
		'.cm-sent-dot': { display: 'inline-block', width: '4px', height: '4px', marginTop: '9px', borderRadius: '50%', backgroundColor: 'var(--ok)' },
		'.cm-panels': { backgroundColor: 'var(--chrome)', color: 'var(--text)', borderBottom: '1px solid var(--line)' },
		'.cm-panels input, .cm-panels button': { font: 'inherit', fontSize: '12px' },
		'.cm-searchMatch': { backgroundColor: 'rgba(224,176,74,0.3)' },
		'.cm-searchMatch-selected': { backgroundColor: 'rgba(224,176,74,0.6)' }
	},
	{ dark: true }
);

const highlight = HighlightStyle.define([
	{ tag: [t.keyword, t.operatorKeyword, t.modifier, t.controlKeyword], color: '#c792ea' },
	{ tag: [t.string, t.special(t.string), t.regexp], color: '#a5d6a7' },
	{ tag: [t.number, t.bool, t.null, t.atom], color: '#f0a870' },
	{ tag: [t.comment, t.lineComment, t.blockComment], color: '#6f7d76', fontStyle: 'italic' },
	{ tag: [t.function(t.variableName), t.function(t.propertyName), t.labelName], color: '#82aaff' },
	{ tag: [t.typeName, t.className, t.namespace], color: '#e0b04a' },
	{ tag: [t.propertyName, t.attributeName], color: '#89ddff' },
	{ tag: [t.tagName, t.heading], color: '#ff8b8b' },
	{ tag: [t.operator, t.punctuation, t.meta], color: '#9aa7a0' },
	{ tag: [t.link, t.url], color: '#6aa8f0', textDecoration: 'underline' },
	{ tag: t.strong, fontWeight: 'bold' },
	{ tag: t.emphasis, fontStyle: 'italic' }
]);

export function viewerExtensions(opts: ViewerOpts): Extension[] {
	let prev: [number, number] | null = null;
	const inSent = (line: number) => opts.sent().some(([a, b]) => line >= a && line <= b);
	return [
		lineNumbers({
			domEventHandlers: {
				mousedown(view, block, e) {
					const line = view.state.doc.lineAt(block.from).number;
					const range = gutterSelect(prev, line, (e as MouseEvent).shiftKey);
					prev = range;
					view.dispatch({ effects: setSelectedLines.of(range) });
					opts.onGutterSelect(range);
					e.preventDefault();
					return true;
				}
			}
		}),
		gutter({
			class: 'cm-sent-gutter',
			lineMarker: (view, line) => (inSent(view.state.doc.lineAt(line.from).number) ? sentMarker : null),
			lineMarkerChange: (u) => u.transactions.some((tr) => tr.effects.some((e) => e.is(sentChanged))),
			initialSpacer: () => sentMarker
		}),
		highlightActiveLine(),
		selectedLines,
		search({ top: true }),
		keymap.of([...searchKeymap, { key: 'Mod-g', run: gotoLine }, ...defaultKeymap]),
		syntaxHighlighting(highlight),
		EditorView.updateListener.of((u) => {
			if (!u.selectionSet || !opts.onTextSelect) return;
			const m = u.state.selection.main;
			if (m.empty) {
				prev = null;
				return opts.onTextSelect(null);
			}
			const a = u.state.doc.lineAt(m.from);
			const b = u.state.doc.lineAt(m.to);
			prev = null;
			opts.onTextSelect(textSelectionToLines(a.number, b.number, m.to - b.from));
		}),
		theme
	];
}

export type EditOpts = { onSave: () => void; onFormat: () => void };

/** The view's mode: read-only (the default viewer) or editing; swap it through a Compartment. */
export function modeExtensions(edit: EditOpts | null): Extension[] {
	if (!edit) {
		return [
			EditorState.readOnly.of(true),
			EditorView.editable.of(false),
			// Non-editable content gets no tabindex from CodeMirror; without it keys never reach the editor.
			EditorView.contentAttributes.of({ tabindex: '0' })
		];
	}
	const run = (f: () => void) => () => (f(), true);
	return [
		history(),
		indentOnInput(),
		bracketMatching(),
		Prec.high(
			keymap.of([
				{ key: 'Mod-s', run: run(edit.onSave), preventDefault: true },
				{ key: 'Shift-Alt-f', run: run(edit.onFormat), preventDefault: true },
				...historyKeymap,
				indentWithTab
			])
		),
		EditorView.theme({ '.cm-content': { caretColor: 'var(--text)' }, '.cm-cursor': { borderLeftColor: 'var(--text)' } })
	];
}

/** Lazy language support by file name; null when none matches. */
export async function loadLanguage(name: string): Promise<LanguageSupport | null> {
	const desc = LanguageDescription.matchFilename(languages, name);
	return desc ? desc.load().catch(() => null) : null;
}

