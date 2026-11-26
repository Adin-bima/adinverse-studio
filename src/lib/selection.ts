/** Ascending 1-based line range from two lines in any order. */
export function lineRange(anchorLine: number, headLine: number): [number, number] {
	return anchorLine <= headLine ? [anchorLine, headLine] : [headLine, anchorLine];
}

/** Gutter click selects one line; Shift+click extends from the start of the previous range. */
export function gutterSelect(prev: [number, number] | null, line: number, shift: boolean): [number, number] {
	if (!shift || !prev) return [line, line];
	return lineRange(prev[0], line);
}

/** A text selection that ends at column 0 of a later line does not include that line. */
export function textSelectionToLines(fromLine: number, toLine: number, toCol: number): [number, number] {
	const end = toCol === 0 && toLine > fromLine ? toLine - 1 : toLine;
	return [fromLine, end];
}

/** Range for Alt+K: in rendered markdown only the live text selection counts, so a stale gutter range is ignored. */
export function mentionRange(
	inRender: boolean,
	renderSelection: [number, number] | null,
	picked: [number, number] | null
): [number, number] | null {
	return inRender ? renderSelection : picked;
}
