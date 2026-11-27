<script lang="ts">
	import { onDestroy, onMount, untrack } from 'svelte';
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
	import { canAttach, canFit } from '../lib/panels';
	import { matchShortcut, matchZoom } from '../lib/shortcuts';
	import { linkHint, openTerminalLink, openTerminalPath, oscHint, type CellRef } from '../lib/term-open';
	import { findPaths, hitAtCell, rowText, type PathHit } from '../lib/term-links';
	import { decidePaste, hasControlChars, isPasteKey, paneToFocus, pathStyle, typedPaths } from '../lib/term-drop';
	import { registerDropHost } from '../lib/term-drop-host';
	import { ModClicks, paneRow } from '../lib/mod-click';
	import { panelOpen, prefs, ptySizes, setStatus, statuses, views } from '../lib/stores';
	import { toast } from '../lib/toast';
	import { isLinux, useWebgl } from '../lib/settings';
	import { termFontSize, uiZoom, ZOOM_REFIT_MS } from '../lib/zoom';
	import { viewportRect } from '../lib/uiscale';
	import { get } from 'svelte/store';
	import PaneMenuLayer from './PaneMenuLayer.svelte';
	import StoppedPanel from './StoppedPanel.svelte';

	let {
		name,
		visible,
		minimized = false,
		covered = false
	}: { name: string; visible: boolean; minimized?: boolean; covered?: boolean } = $props();

	const platform = navigator.platform.startsWith('Mac') ? 'mac' : 'other';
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

	let gl: WebglAddon | null = null;

	/** Loads or disposes the WebGL addon; without it xterm uses its DOM renderer. */
	function setWebgl(t: Terminal, on: boolean) {
		if (!on) {
			gl?.dispose();
			gl = null;
			return;
		}
		if (gl) return;
		try {
			const addon = new WebglAddon();
			addon.onContextLoss(() => {
				addon.dispose();
				if (gl === addon) gl = null;
			});
			t.loadAddon(addon);
			gl = addon;
		} catch (e) {
			console.warn('WebGL renderer unavailable', e);
		}
	}

	// A changed pref switches live terminals too; the cell size is re-read after the next frame.
	$effect(() => {
		const want = useWebgl($prefs.terminalRenderer, isLinux());
		untrack(() => {
			if (!term) return;
			setWebgl(term, want);
			requestAnimationFrame(() => apply());
		});
	});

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
			await Promise.all([
				document.fonts.load('400 13px "Herdr Term Mono"'),
				document.fonts.load('600 13px "Herdr Term Mono"')
			]);
		} catch {
			// Fallback font metrics still work.
		}
		if (destroyed) return;
		const t = new Terminal({
			scrollback: 0,
			fontFamily: '"Herdr Term Mono", "JetBrains Mono", monospace',
			fontSize: termFontSize(get(uiZoom)),
			fontWeight: 400,
			fontWeightBold: 600,
			lineHeight: 1,
			cursorBlink: false,
			allowProposedApi: true,
			// OSC 8 hyperlinks (Claude Code prints file links this way). Without a handler xterm
			// opens them in a new window; here they go to the viewer, http(s) to the browser.
			linkHandler: {
				allowNonHttpProtocols: true,
				activate(e, uri, range) {
					if (linkMod(e)) void openTerminalLink(name, uri, linkCell(t, range.start.x - 1, range.start.y));
				},
				hover(_e, uri, range) {
					const at = linkCell(t, range.start.x - 1, range.start.y);
					hoverLink(
						() => void openTerminalLink(name, uri, at),
						() => oscHint(name, at, uri)
					);
				},
				leave() {
					leaveLink();
				}
			},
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
		setWebgl(t, useWebgl(get(prefs).terminalRenderer, isLinux()));
		registerPathLinks(t);
		t.attachCustomKeyEventHandler((e) => {
			if (isMenuKey(e)) {
				if (e.type === 'keydown') {
					e.preventDefault();
					openKeyboardMenu();
				}
				return false;
			}
			if (isPasteKey(e, platform === 'mac')) {
				if (e.type === 'keydown') {
					e.preventDefault();
					void smartPaste();
				}
				return false;
			}
			// Zoom keys belong to the GUI (the TUI never sees them).
			return matchShortcut(e, platform) === null && matchZoom(e, platform) === null;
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
		wantStart = status?.status !== 'stopped' && status?.status !== 'error';
		maybeStart();
	}

	// Ctrl (Cmd on macOS) state, from the last key or mouse event over the terminal; links exist
	// only while it is held, so a plain hover shows nothing and a plain click goes to the TUI.
	let modHeld = false;

	function trackMod(e: KeyboardEvent | MouseEvent) {
		modHeld = e.ctrlKey || e.metaKey;
	}

	/** Ctrl+click opens a link (Cmd+click on macOS, where Ctrl+click is the secondary click). */
	function linkMod(e: MouseEvent): boolean {
		return platform === 'mac' ? e.metaKey : e.ctrlKey || e.metaKey;
	}

	// The link under the pointer, set by xterm's hover (OSC 8 links always, path links while
	// Ctrl/Cmd is held) and cleared on leave.
	let hoveredLink: (() => void) | null = null;
	// Ctrl/Cmd presses kept from xterm, with their release, click and auxclick.
	const clicks = new ModClicks(platform === 'mac');
	const info = (e: MouseEvent) => ({ button: e.button, ctrlKey: e.ctrlKey, metaKey: e.metaKey, x: e.clientX, y: e.clientY });

	/** Remembers the hovered link; while Ctrl/Cmd is held its title says what a click does. */
	function hoverLink(open: () => void, hint: () => Promise<string>) {
		hoveredLink = open;
		if (!modHeld) return;
		hint().then(
			(text) => {
				if (hoveredLink === open) outer.title = text;
			},
			() => {}
		);
	}

	function leaveLink() {
		hoveredLink = null;
		outer.removeAttribute('title');
	}

	/**
	 * Every Ctrl/Cmd press and release on the terminal stays out of xterm, so it is never
	 * reported to herdr or the pane program (one of them handed a Claude Code file link to the
	 * OS opener). TUIs lose Ctrl+click; plain clicks and secondary clicks are untouched.
	 */
	function onModDown(e: MouseEvent): boolean {
		if (!onTerminal(e) || !clicks.down(info(e))) return false;
		e.preventDefault();
		e.stopPropagation();
		return true;
	}

	/** Only the release of a swallowed press is kept; an unmoved, still-modified primary click opens the link under the pointer. */
	function onModUp(e: MouseEvent): boolean {
		const r = clicks.up(info(e));
		if (!r.swallow) return false;
		e.preventDefault();
		e.stopPropagation();
		if (r.open) openLinkAt(e);
		return true;
	}

	/** `click` / `auxclick` after a swallowed release (also stops X11 middle-click paste). */
	function onModClick(e: MouseEvent) {
		if (!clicks.click(e.button)) return;
		e.preventDefault();
		e.stopPropagation();
	}

	/** A release outside the terminal ends a swallowed press of that button. */
	function onWindowUp(e: MouseEvent) {
		if (!(e.target instanceof Node && outer?.contains(e.target))) clicks.cancel(e.button);
	}

	/** The hovered link (OSC 8 or path), else a path found on the clicked cell's row. */
	function openLinkAt(e: MouseEvent) {
		if (hoveredLink) return hoveredLink();
		const t = term;
		if (!t || cell.w === 0 || cell.h === 0) return;
		const p = hostPoint(e);
		const { col, row } = cellAt(p.x, p.y, cell, crop);
		const buf = t.buffer.active;
		const line = buf.getLine(buf.viewportY + row);
		if (!line) return;
		const { text, cellOf } = rowText((x) => line.getCell(x), line.length);
		const hit = hitAtCell(findPaths(text, platform === 'other' && navigator.platform.startsWith('Win')), cellOf, col);
		if (!hit) return;
		// Same pane row as `linkCell`: scrollback rows have none (the focused pane stands in).
		const pr = paneRow(buf.viewportY, buf.baseY, row);
		void openTerminalPath(name, hit, pr === null ? null : { col: cellOf[hit.start], row: pr, crop });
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

	let rowCache: { y: number; text: string; hits: PathHit[] } | null = null;

	/** Paths in terminal output: the hovered row is scanned on demand, never the whole buffer. */
	function registerPathLinks(t: Terminal) {
		t.registerLinkProvider({
			provideLinks(y, done) {
				if (!modHeld) return done(undefined);
				const line = t.buffer.active.getLine(y - 1);
				if (!line) return done(undefined);
				const { text, cellOf } = rowText((x) => line.getCell(x), line.length);
				// Hovering along one row asks again for every cell: reuse its matches.
				let hits: PathHit[];
				if (rowCache && rowCache.y === y && rowCache.text === text) hits = rowCache.hits;
				else {
					hits = findPaths(text, platform === 'other' && navigator.platform.startsWith('Win'));
					rowCache = { y, text, hits };
				}
				done(
					hits.length === 0
						? undefined
						: hits.map((h) => ({
								range: { start: { x: cellOf[h.start] + 1, y }, end: { x: cellOf[h.end - 1] + 1, y } },
								text: text.slice(h.start, h.end),
								decorations: { underline: true, pointerCursor: true },
								hover() {
									const at = linkCell(t, cellOf[h.start], y);
									hoverLink(
										() => void openTerminalPath(name, h, at),
										() => linkHint(name, at, h)
									);
								},
								leave() {
									leaveLink();
								},
								activate(e: MouseEvent) {
									if (linkMod(e)) void openTerminalPath(name, h, linkCell(t, cellOf[h.start], y));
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
		if (!term || !fit || !canFit({ visible, minimized, w: outerSize.w, h: outerSize.h })) return;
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
		sized = true;
		scheduleResize();
		maybeStart();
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

	// An attach needs a measured size and a visible host: a host created while minimized
	// waits for the first restore, so herdr's client is never resized to xterm's 80x24 default.
	let wantStart = false;
	let sized = false;

	function maybeStart() {
		if (wantStart && !attached && canAttach({ minimized, sized })) start();
	}

	function requestStart() {
		wantStart = true;
		maybeStart();
	}

	function start() {
		if (!term) return;
		wantStart = false;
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

	// Global zoom scales the xterm font (whole-pixel cell widths, see `termFontSize`). The
	// option is set at once; the re-fit is one debounced `apply`, gated by `canFit`, so a
	// minimized host sends no resize and the restore path fits once.
	let zoomTimer: ReturnType<typeof setTimeout> | undefined;
	let zoomSeen = get(uiZoom);
	$effect(() => {
		const z = $uiZoom;
		if (!ready || !term || z === zoomSeen) return;
		zoomSeen = z;
		term.options.fontSize = termFontSize(z);
		clearTimeout(zoomTimer);
		zoomTimer = setTimeout(() => {
			if (destroyed) return;
			outerSize = { w: outer.clientWidth, h: outer.clientHeight };
			apply();
		}, ZOOM_REFIT_MS);
	});

	// Minimized: drop a pending pty_resize and send none until restore. Restore: fit once, focus.
	let wasMinimized = false;
	$effect(() => {
		const m = minimized;
		if (!ready || m === wasMinimized) return;
		wasMinimized = m;
		untrack(() => {
			if (m) {
				clearTimeout(resizeTimer);
				return;
			}
			requestAnimationFrame(() => {
				outerSize = { w: outer.clientWidth, h: outer.clientHeight };
				apply();
				focusTerm();
			});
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
		if (s === 'stopped' || s === 'error') {
			attached = false;
			wantStart = false;
		} else if (s === 'running' && !attached) untrack(requestStart);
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

	/** Clipboard into the PTY: file paths and screenshot paths instead of their bytes, text as before. */
	async function smartPaste() {
		try {
			const d = decidePaste(await api.clipboardPasteSnapshot());
			if (d.kind === 'text') pasteText(d.text);
			else if (d.kind === 'paths') typePaths(d.paths);
		} catch (e) {
			toast(api.errorText(e));
		}
	}

	function typePaths(paths: string[]) {
		if (paths.some(hasControlChars)) toast('Path berisi karakter kontrol, tidak ditempel');
		const text = typedPaths(paths, pathStyle(navigator.platform));
		if (text) pasteText(text.trimEnd() + ' ');
	}

	/** A drop goes to the pane under the cursor: focus it first, falling back to the focused pane. */
	async function dropPaths(paths: string[], x: number, y: number) {
		if (outer && cell.w > 0 && cell.h > 0) {
			const r = viewportRect(outer);
			const hit = hitPane(view?.layout ?? null, view?.focusedPaneId ?? null, x - r.left, y - r.top, cell, crop);
			const target = paneToFocus(hit.paneId, view?.focusedPaneId ?? null);
			if (target) await api.herdrCall(name, 'pane.focus', { pane_id: target }).catch(() => {});
		}
		typePaths(paths);
	}

	let dropOver = $state(false);
	onMount(() =>
		registerDropHost({
			el: () => outer,
			active: () => visible && ready && !showStopped && !minimized && !covered,
			over: (on) => (dropOver = on),
			drop: dropPaths
		})
	);

	onDestroy(() => {
		destroyed = true;
		clearTimeout(resizeTimer);
		clearTimeout(zoomTimer);
		clearTimeout(settleTimer);
		clearTimeout(swallowTimer);
		observer?.disconnect();
		gl = null;
		term?.dispose();
		term = null;
	});
</script>

<svelte:window
	onkeydown={trackMod}
	onkeyup={trackMod}
	onmouseupcapture={onWindowUp}
	onblur={() => {
		modHeld = false;
		clicks.reset();
	}}
/>

<!-- Pointer handling only: keyboard menus go through xterm's key handler. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
	class="host"
	class:drop-over={dropOver}
	role="presentation"
	bind:this={outer}
	hidden={!visible}
	onmousedowncapture={(e) => onModDown(e) || onRightDown(e)}
	onmouseupcapture={(e) => onModUp(e) || onRightUp(e)}
	onclickcapture={onModClick}
	onauxclickcapture={onModClick}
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
		paste={smartPaste}
		onDone={focusTerm}
	/>
	{#if showStopped}
		<StoppedPanel {name} message={status?.message} error={status?.status === 'error'} onStart={requestStart} />
	{/if}
</div>

<style>
	.host {
		position: absolute;
		inset: 0;
		background: var(--bg);
		overflow: hidden;
	}
	.host.drop-over::after {
		content: '';
		position: absolute;
		inset: 0;
		pointer-events: none;
		border: 2px solid var(--working);
		background: color-mix(in srgb, var(--working) 10%, transparent);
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
