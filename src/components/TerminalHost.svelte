<script lang="ts">
	import { onDestroy, untrack } from 'svelte';
	import { Terminal } from '@xterm/xterm';
	import { FitAddon } from '@xterm/addon-fit';
	import { WebglAddon } from '@xterm/addon-webgl';
	import '@xterm/xterm/css/xterm.css';
	import * as api from '../lib/api';
	import { ChromeLearner, cropFromInsets, type Crop } from '../lib/crop';
	import { matchShortcut } from '../lib/shortcuts';
	import { panelOpen, ptySizes, setStatus, statuses, views } from '../lib/stores';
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
	let inner: HTMLDivElement;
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
		t.attachCustomKeyEventHandler((e) => matchShortcut(e, platform) === null);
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

	onDestroy(() => {
		destroyed = true;
		clearTimeout(resizeTimer);
		clearTimeout(settleTimer);
		observer?.disconnect();
		term?.dispose();
		term = null;
	});
</script>

<div class="host" bind:this={outer} hidden={!visible}>
	<div
		class="clip"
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
