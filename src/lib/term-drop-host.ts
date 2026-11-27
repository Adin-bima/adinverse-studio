import { getCurrentWebview } from '@tauri-apps/api/webview';
import { dropTarget } from './term-drop';
import { viewportRect } from './uiscale';

/** A terminal that accepts files dropped from the OS file manager. */
export type DropHost = {
	el: () => HTMLElement | undefined;
	active: () => boolean;
	over: (on: boolean) => void;
	/** `x`/`y` are viewport CSS px. */
	drop: (paths: string[], x: number, y: number) => void;
};

const hosts = new Set<DropHost>();
let unlisten: Promise<() => void> | null = null;
let hot: DropHost | null = null;

function hit(px: number, py: number): DropHost | null {
	const dpr = window.devicePixelRatio || 1;
	const live = [...hosts].flatMap((h) => {
		const el = h.el();
		return el && h.active() ? [{ h, rect: viewportRect(el) }] : [];
	});
	return dropTarget(live, px / dpr, py / dpr)?.h ?? null;
}

function setHot(h: DropHost | null) {
	if (h === hot) return;
	hot?.over(false);
	hot = h;
	hot?.over(true);
}

function listen() {
	unlisten = getCurrentWebview().onDragDropEvent((e) => {
		const p = e.payload;
		if (p.type === 'leave') return setHot(null);
		const target = hit(p.position.x, p.position.y);
		if (p.type === 'drop') {
			setHot(null);
			if (target && p.paths.length) {
				const dpr = window.devicePixelRatio || 1;
				target.drop(p.paths, p.position.x / dpr, p.position.y / dpr);
			}
			return;
		}
		setHot(target);
	});
}

/** Registers a terminal for file drops; the returned function removes it. */
export function registerDropHost(h: DropHost): () => void {
	hosts.add(h);
	if (!unlisten) listen();
	return () => {
		hosts.delete(h);
		if (hot === h) hot = null;
		if (!hosts.size && unlisten) {
			const u = unlisten;
			unlisten = null;
			void u.then((f) => f()).catch(() => {});
		}
	};
}
