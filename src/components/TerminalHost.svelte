<script lang="ts">
	import { onDestroy, untrack } from 'svelte';
	import { FOCUS_TERMINAL } from '../lib/navigate';
	import { Terminal } from '@xterm/xterm';
	import { FitAddon } from '@xterm/addon-fit';
	import { WebglAddon } from '@xterm/addon-webgl';
	import '@xterm/xterm/css/xterm.css';
	import * as api from '../lib/api';
	import { ChromeLearner, cropFromInsets, type Crop } from '../lib/crop';
	import { cellAt, hitPane, paneAtCell, paneRect, passthroughClick, rectToPx } from '../lib/hittest';
	import { foregroundTakesMouse, isMenuKey, pasteData } from '../lib/pane-actions';
	import { markPendingClick, setLastActiveFromClick, setLastActiveFromInput } from '../lib/last-pane';
	import { matchShortcut } from '../lib/shortcuts';
	import { openTerminalPath, paneForCell, previewPath, type CellRef } from '../lib/term-open';
	import { findPaths, rowText } from '../lib/term-links';
	import { panelOpen, ptySizes, setStatus, statuses, views } from '../lib/stores';
	import { toast } from '../lib/toast';
	import PaneMenuLayer from './PaneMenuLayer.svelte';
	import StoppedPanel from './StoppedPanel.svelte';

	let { name, visible }: { name: string; visible: boolean } = $props();

	const platform = navigator.platform.startsWith('Mac') ? 'mac' : 'other';
	// Renderer switch: false falls back to xterm's DOM renderer.
	const USE_WEBGL = true;
	// Key-to-echo timing in the console: set localStorage.debugLatency = '1'.
	const DEBUG_LATENCY = (() => {
		try {
			return localStorage.getItem('debugLatency') === '1';
		} catch {
			return false;
		}
	})();

	/** Snaps a CSS px length to whole device pixels, so the canvas is not resampled. */
	function devicePx(v: number): number {
		const dpr = window.devicePixelRatio || 1;
		return Math.round(v * dpr) / dpr;
	}

	let outer: HTMLDivElement;
	let clip: HTMLDivElement;
	let inner: HTMLDivElement;
	let paneMenuLayer = $state<ReturnType<typeof PaneMenuLayer> | null>(null);
	let term: Terminal | null = null;
	let fit: FitAddon | null = null;
	let observer: ResizeObserver | null = null;
	let resizeTimer: ReturnType<typeof setTimeout> | undefined;

	let initStarted = false;
	let destroyed = false;
	let ready = $state(false);
	let outerSize = $state({ w: 0, h: 0 });
	let cell = $state({ w: 0, h: 0 });
	let crop = $state<Crop>({ left: 0, top: 0, right: 0, bottom: 0, ptyCols: 0, ptyRows: 0 });
	let visibleCells = $state({ cols: 0, rows: 0 });

	// An attach has been issued since the last stop/error. Cleared when the
	// session stops, so the next `running` attaches a fresh PTY client.
	let attached = false;
	// PTY size this host last sent (attach or pty_resize) and when.
	let lastSent = { cols: 0, rows: 0 };
	let lastSentAt = 0;
	let layoutKey = '';
	// herdr's chrome insets, learned from settled views only.
	const chrome = new ChromeLearner();
	let settleTimer: ReturnType<typeof setTimeout> | undefined;

	const status = $derived($statuses[name]);
	const view = $derived($views[name] ?? null);
	const area = $derived($views[name]?.layoutArea ?? null);
	// The PTY size `area` is expressed in, as applied by the backend.
	const base = $derived($ptySizes[name] ?? null);
	const showStopped = $derived(status?.status === 'stopped' || status?.status === 'error');

	async function init() {
		try {
			await document.fonts.load('400 13px "JetBrains Mono"');
		} catch {
			// Fallback font metrics still work.
		}
		if (destroyed) return;
		const t = new Terminal({
			scrollback: 0,
			fontFamily: '"JetBrains Mono", monospace',
			fontSize: 13,
			fontWeight: 400,
			fontWeightBold: 600,
			lineHeight: 1,
			cursorBlink: false,
			allowProposedApi: true,
			theme: {
				background: '#121614',
				foreground: '#dfe6e1',
				cursor: '#dfe6e1',
				cursorAccent: '#121614',
				selectionBackground: '#2c3631'
			}
		});
		fit = new FitAddon();
		t.loadAddon(fit);
		t.open(inner);
		if (USE_WEBGL) {
			try {
				const gl = new WebglAddon();
				gl.onContextLoss(() => gl.dispose());
				t.loadAddon(gl);
			} catch (e) {
				// xterm keeps its built-in DOM renderer.
				console.warn('WebGL renderer unavailable', e);
			}
		}
		registerPathLinks(t);
		t.attachCustomKeyEventHandler((e) => {
			if (isMenuKey(e)) {
				if (e.type === 'keydown') {
					e.preventDefault();
					openKeyboardMenu();
				}
				return false;
			}
			return matchShortcut(e, platform) === null;
		});
		t.onData(send);
		term = t;
		observer = new ResizeObserver(() => {
			outerSize = { w: outer.clientWidth, h: outer.clientHeight };
			apply();
		});
		observer.observe(outer);
		outerSize = { w: outer.clientWidth, h: outer.clientHeight };
		ready = true;
		apply();
		// The renderer may report cell size only after its first frame.
		requestAnimationFrame(() => apply());
		if (status?.status !== 'stopped' && status?.status !== 'error') start();
	}

	// Ctrl (Cmd on macOS) state, from the last key or mouse event over the terminal; links exist
	// only while it is held, so a plain hover shows nothing and a plain click goes to the TUI.
	let modHeld = false;

	function trackMod(e: KeyboardEvent | MouseEvent) {
		modHeld = e.ctrlKey || e.metaKey;
	}

	/**
	 * PTY cell of a link: `x` is its 0-based column, `y` the 1-based buffer line from xterm.
	 * Lines in the scrollback above the live screen have no pane: null.
	 */
	function linkCell(t: Terminal, x: number, y: number): CellRef | null {
		const row = y - 1 - t.buffer.active.baseY;
		return row >= 0 ? { col: x, row, crop } : null;
	}

	/**
	 * Left click: the pane under the pointer becomes the last active pane at once. When the
	 * hit-test cannot tell (another client owns the layout), the pane herdr focuses next does.
	 */
	function onLeftDown(e: MouseEvent) {
		if (e.button !== 0) return;
		const focused = view?.focusedPaneId ?? null;
		if (cell.w > 0 && cell.h > 0 && onTerminal(e)) {
			const p = hostPoint(e);
			const { col, row } = cellAt(p.x, p.y, cell, crop);
			const hit = paneAtCell(view?.layout ?? null, focused, col, row, crop);
			if (hit.exact && hit.paneId) return setLastActiveFromClick({ session: name, paneId: hit.paneId });
		}
		markPendingClick(name, focused);
	}

	/** Paths in terminal output: the hovered row is scanned on demand, never the whole buffer. */
	function registerPathLinks(t: Terminal) {
		t.registerLinkProvider({
			provideLinks(y, done) {
				if (!modHeld) return done(undefined);
				const line = t.buffer.active.getLine(y - 1);
				if (!line) return done(undefined);
				const { text, cellOf } = rowText((x) => line.getCell(x), line.length);
				const hits = findPaths(text, platform === 'other' && navigator.platform.startsWith('Win'));
				done(
					hits.length === 0
						? undefined
						: hits.map((h) => ({
								range: { start: { x: cellOf[h.start] + 1, y }, end: { x: cellOf[h.end - 1] + 1, y } },
								text: text.slice(h.start, h.end),
								decorations: { underline: true, pointerCursor: true },
								// Which file a click opens, shown while hovering when the pane is a guess.
								hover() {
									const at = linkCell(t, cellOf[h.start], y);
									if (!paneForCell(name, at).exact) outer.title = previewPath(name, at, h);
								},
								leave() {
									outer.removeAttribute('title');
								},
								activate(e: MouseEvent) {
									if (e.ctrlKey || e.metaKey) void openTerminalPath(name, h, linkCell(t, cellOf[h.start], y));
								}
							}))
				);
			}
		});
	}

	/** Cell size in CSS px, from the renderer (the same source FitAddon uses). */
	function cellSize(t: Terminal) {
		const dims = (t as any)._core?._renderService?.dimensions?.css?.cell;
		return dims && dims.width > 0 && dims.height > 0 ? { w: dims.width, h: dims.height } : null;
	}

	/** Recomputes crop and terminal size from the visible area and `layoutArea`. */
	function apply() {
		if (!term || !fit || !visible || outerSize.w === 0 || outerSize.h === 0) return;
		const c = cellSize(term);
		if (!c) return;
		cell = c;
		// `inner` has the visible area's size, so FitAddon proposes visible cells.
		inner.style.width = `${outerSize.w}px`;
		inner.style.height = `${outerSize.h}px`;
		const dims = fit.proposeDimensions();
		if (!dims || isNaN(dims.cols)) return;
		// Rows straight from the container, so the clip never ends below it.
		const rows = Math.max(1, Math.floor(outer.clientHeight / c.h));
		const cols = Math.max(1, dims.cols);
		// Before the first settled view: no crop.
		const next: Crop = cropFromInsets(chrome.insets, cols, rows);
		visibleCells = { cols, rows };
		crop = next;
		if (term.cols !== next.ptyCols || term.rows !== next.ptyRows) {
			term.resize(next.ptyCols, next.ptyRows);
		}
		scheduleResize();
	}

	// Input goes out in order: one pty_write in flight at a time, and what
	// arrives meanwhile (keys, mouse reports) is batched into the next one.
	let pending = '';
	let writing = false;

	function send(data: string) {
		if (!attached) return;
		setLastActiveFromInput(name, $views[name]?.focusedPaneId ?? null);
		if (DEBUG_LATENCY && data.length === 1 && !probe) probe = { t0: performance.now(), write: 0, first: 0 };
		pending += data;
		if (!writing) flush();
	}

	async function flush() {
		writing = true;
		while (pending) {
			const chunk = pending;
			pending = '';
			await api.ptyWrite(name, chunk).catch(() => {});
			if (probe && !probe.write) probe.write = performance.now() - probe.t0;
		}
		writing = false;
	}

	function scheduleResize() {
		clearTimeout(resizeTimer);
		resizeTimer = setTimeout(() => {
			if (!term || !attached) return;
			const { cols, rows } = term;
			if (cols === lastSent.cols && rows === lastSent.rows) return;
			lastSent = { cols, rows };
			lastSentAt = performance.now();
			api.ptyResize(name, cols, rows).catch(() => {});
		}, 50);
	}

	type Probe = { t0: number; write: number; first: number };
	let probe: Probe | null = null;
	const samples: { write: number; first: number; painted: number }[] = [];

	function onBytes(bytes: Uint8Array) {
		const p = probe;
		if (!p || p.first) {
			term?.write(bytes);
			return;
		}
		p.first = performance.now() - p.t0;
		probe = null;
		term?.write(bytes, () => {
			samples.push({ write: p.write, first: p.first, painted: performance.now() - p.t0 });
			if (samples.length % 50 === 0) logLatency();
		});
	}

	function logLatency() {
		const q = (k: 'write' | 'first' | 'painted', f: number) => {
			const v = samples.map((x) => x[k]).sort((a, b) => a - b);
			return v[Math.min(v.length - 1, Math.floor(v.length * f))].toFixed(1);
		};
		console.info(
			`[latency ${name}] n=${samples.length} ms p50/p95: pty_write ${q('write', 0.5)}/${q('write', 0.95)}, ` +
				`first output ${q('first', 0.5)}/${q('first', 0.95)}, parsed ${q('painted', 0.5)}/${q('painted', 0.95)}`
		);
	}

	function start() {
		if (!term) return;
		attached = true;
		const { cols, rows } = term;
		lastSent = { cols, rows };
		lastSentAt = performance.now();
		api
			.attach(name, cols, rows, onBytes)
			.catch((e) => setStatus(name, { status: 'error', message: api.errorText(e) }));
		focusTerm();
	}

	// "Buka pane" and Alt+Enter from the mention popover: take keyboard focus after the session switch.
	$effect(() => {
		const on = (e: Event) => {
			if ((e as CustomEvent<string>).detail === name) setTimeout(focusTerm, 0);
		};
		window.addEventListener(FOCUS_TERMINAL, on);
		return () => window.removeEventListener(FOCUS_TERMINAL, on);
	});

	function focusTerm() {
		if (visible && !$panelOpen && !showStopped) term?.focus();
	}

	// First time visible: create the terminal and attach.
	$effect(() => {
		if (visible && !initStarted && outer) {
			initStarted = true;
			init();
		}
	});

	// Becoming visible again: re-measure (hidden hosts report size 0) and focus.
	$effect(() => {
		if (!visible || !ready) return;
		untrack(() => {
			outerSize = { w: outer.clientWidth, h: outer.clientHeight };
			apply();
			focusTerm();
		});
	});

	// New layout or PTY size from the backend: learn the chrome from it.
	$effect(() => {
		const a = area;
		const b = base;
		if (!ready) return;
		const key = `${a ? `${a.x},${a.y},${a.width},${a.height}` : ''}@${b ? `${b.cols}x${b.rows}` : ''}`;
		if (key === layoutKey) return;
		layoutKey = key;
		untrack(learn);
	});

	/** Learns the chrome from the current view once it is settled; re-crops on change. */
	function learn() {
		clearTimeout(settleTimer);
		const vis = visibleCells.cols > 0 ? visibleCells : null;
		const r = chrome.observe(area, base, attached ? lastSent : null, lastSentAt, performance.now(), vis);
		if (r === 'changed') apply();
		else if (typeof r === 'number') settleTimer = setTimeout(learn, r + 5);
	}

	// The + Session panel closed: give the keyboard back to the terminal.
	$effect(() => {
		if ($panelOpen || !ready) return;
		untrack(focusTerm);
	});

	// Stop clears the attach; `running` after that attaches again.
	$effect(() => {
		const s = status?.status;
		if (!ready) return;
		if (s === 'stopped' || s === 'error') attached = false;
		else if (s === 'running' && !attached) untrack(start);
	});

	// Right-click on the terminal: the GUI pane menu, not herdr's. Handled in
	// the capture phase on `.host`, so xterm never reports the click to the PTY.
	// The contextmenu event that follows a handled click or menu key is swallowed;
	// the flag expires in case the platform sends none.
	let swallowContext = false;
	let swallowTimer: ReturnType<typeof setTimeout> | undefined;
	const SWALLOW_MS = 1000;

	function swallowNextContext() {
		swallowContext = true;
		clearTimeout(swallowTimer);
		swallowTimer = setTimeout(() => (swallowContext = false), SWALLOW_MS);
	}

	/** Right button, or Ctrl+click on macOS (its secondary click). */
	function isSecondary(e: MouseEvent): boolean {
		return e.button === 2 || (platform === 'mac' && e.button === 0 && e.ctrlKey);
	}

	function onTerminal(e: Event): boolean {
		return ready && !showStopped && e.target instanceof Node && clip.contains(e.target);
	}

	function hostPoint(e: MouseEvent) {
		const r = outer.getBoundingClientRect();
		return { x: e.clientX - r.left, y: e.clientY - r.top };
	}

	function onRightDown(e: MouseEvent) {
		if (!isSecondary(e) || !onTerminal(e)) return;
		e.preventDefault();
		e.stopPropagation();
		swallowNextContext();
		if (cell.w === 0 || cell.h === 0) return;
		const p = hostPoint(e);
		const hit = hitPane(view?.layout ?? null, view?.focusedPaneId ?? null, p.x, p.y, cell, crop);
		if (e.shiftKey) {
			passThrough(hit.col, hit.row);
			return;
		}
		if (hit.paneId) paneMenuLayer?.open(hit.paneId, { x: e.clientX, y: e.clientY });
	}

	/**
	 * Shift+right-click: the pane's program gets the click through herdr's API,
	 * not our PTY (herdr would open its own menu). Sent only when the pane's
	 * foreground program is not a plain shell, so no escape text lands at a prompt.
	 */
	async function passThrough(col: number, row: number) {
		const r = passthroughClick(view?.layout ?? null, crop, col, row);
		if (r === 'foreign') {
			toast('Klik kanan ke program tidak tersedia saat layout dipegang client lain');
			return;
		}
		if (!r) return;
		let info: unknown;
		try {
			info = await api.herdrCall(name, 'pane.process_info', { pane_id: r.paneId });
		} catch (e) {
			// Unknown foreground program: send nothing.
			toast(api.errorText(e));
			return;
		}
		if (!foregroundTakesMouse(info)) {
			toast('Program di pane ini tidak memakai mouse');
			return;
		}
		// The layout may have changed while waiting: only the same pane still
		// under the click gets it, at its current position.
		const now = passthroughClick(view?.layout ?? null, crop, col, row);
		if (!now || now === 'foreign' || now.paneId !== r.paneId) return;
		api
			.herdrCall(name, 'pane.send_text', { pane_id: now.paneId, text: now.text })
			.catch((e) => toast(api.errorText(e)));
	}

	function onRightUp(e: MouseEvent) {
		if (!isSecondary(e) || !onTerminal(e)) return;
		e.preventDefault();
		e.stopPropagation();
		// Windows sends contextmenu after the release, however long the press was.
		swallowNextContext();
	}

	function onContextMenu(e: MouseEvent) {
		if (!onTerminal(e)) return;
		e.preventDefault();
		e.stopPropagation();
		if (swallowContext) {
			swallowContext = false;
			clearTimeout(swallowTimer);
			return;
		}
		// Not after a handled press (keyboard or platform quirk): no position to trust.
		openKeyboardMenu();
	}

	/** Menu key or Shift+F10: the focused pane's menu, at its top-left corner. */
	function openKeyboardMenu() {
		swallowNextContext();
		const id = view?.focusedPaneId;
		if (!id) return;
		const box = placePane(id);
		const r = outer.getBoundingClientRect();
		const x = r.left + Math.max(0, box?.left ?? 0) + 8;
		const y = r.top + Math.max(0, box?.top ?? 0) + 8;
		paneMenuLayer?.open(id, { x, y });
	}

	/** A pane's box in px relative to `.host`, for the rename popover and keyboard menu. */
	function placePane(id: string) {
		const rect = paneRect(view?.layout ?? null, id, crop);
		return rect && cell.w > 0 ? rectToPx(rect, cell, crop) : null;
	}

	/** Clipboard text into the PTY, bracketed when the program asked for it. */
	function pasteText(text: string) {
		if (!term) return;
		send(pasteData(text, term.modes.bracketedPasteMode));
		focusTerm();
	}

	onDestroy(() => {
		destroyed = true;
		clearTimeout(resizeTimer);
		clearTimeout(settleTimer);
		clearTimeout(swallowTimer);
		observer?.disconnect();
		term?.dispose();
		term = null;
	});
</script>

<svelte:window onkeydown={trackMod} onkeyup={trackMod} onblur={() => (modHeld = false)} />

<!-- Pointer handling only: keyboard menus go through xterm's key handler. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
	class="host"
	role="presentation"
	bind:this={outer}
	hidden={!visible}
	onmousedowncapture={onRightDown}
	onmouseupcapture={onRightUp}
	oncontextmenucapture={onContextMenu}
	onmousemovecapture={trackMod}
	onmousedown={onLeftDown}
>
	<div
		class="clip"
		bind:this={clip}
		style:width={ready ? `${devicePx(visibleCells.cols * cell.w)}px` : '100%'}
		style:height={ready ? `${devicePx(visibleCells.rows * cell.h)}px` : '100%'}
	>
		<!-- Shifted with left/top on whole device pixels: a transform would
		     rasterize the canvas at sub-pixel positions and blur it. -->
		<div
			class="term"
			bind:this={inner}
			style:left={`${-devicePx(crop.left * cell.w)}px`}
			style:top={`${-devicePx(crop.top * cell.h)}px`}
		></div>
	</div>
	<PaneMenuLayer
		bind:this={paneMenuLayer}
		session={name}
		{view}
		place={placePane}
		bounds={outerSize}
		paste={pasteText}
		onDone={focusTerm}
	/>
	{#if showStopped}
		<StoppedPanel {name} message={status?.message} error={status?.status === 'error'} onStart={start} />
	{/if}
</div>

<style>
	.host {
		position: absolute;
		inset: 0;
		background: var(--bg);
		overflow: hidden;
	}
	.clip {
		position: absolute;
		top: 0;
		left: 0;
		overflow: hidden;
	}
	.term {
		position: absolute;
		top: 0;
		left: 0;
	}
	/* The screen is wider than `.term` when cropping; let it overflow into `.clip`. */
	.term :global(.xterm) {
		overflow: visible;
	}
</style>
