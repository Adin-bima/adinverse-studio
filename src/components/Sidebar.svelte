<script lang="ts">
	import { onDestroy, tick, untrack } from 'svelte';
	import { get } from 'svelte/store';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { PlusSignIcon, Search01Icon } from '@hugeicons/core-free-icons';
	import { writeText } from '@tauri-apps/plugin-clipboard-manager';
	import * as api from '../lib/api';
	import { copyAgentRef, copyId, copyIds, copySpacesRef } from '../lib/agent-ref';
	import { branches, focusRefresher, syncWatched } from '../lib/branches';
	import { colorKey, colorOf, visibleColors } from '../lib/colors';
	import { favoriteIds, isDoneFav, isLockedFav, setFavDone, toggleFavorite } from '../lib/favorites';
	import { placeOf } from '../lib/places';
	import { unseenWorkspaces } from '../lib/seen';
	import { spaceDescription } from '../lib/describe';
	import { groupSpaces, type SpaceGroup as Group } from '../lib/grouping';
	import { askConfirm, askConfirmLive, openMenu, updateOpenMenu } from '../lib/menu-store';
	import {
		closeSpaceNeedsConfirm,
		bulkSpaceMenu,
		groupMenu,
		sortMenu,
		spaceAutoName,
		spaceMenu,
		spacePath,
		FAV_LOCKED
	} from '../lib/menus';
	import { resizeDelta } from '../lib/panels';
	import { renameParams } from '../lib/rename';
	import { toast } from '../lib/toast';
	import { closeBody, dirtyWarning, runSequential, settleLimited, stoppedText, usesBulkMenu } from '../lib/space-bulk';
	import { planMove, SORT_FIRST, type MovePlan, type MoveWhere } from '../lib/space-move';
	import {
		autoScrollStep,
		dragBlockedReason,
		dragIds,
		dropPosition,
		ghostLabel,
		movedText,
		pastThreshold,
		planDrop,
		slotAt
	} from '../lib/space-dnd';
	import {
		clickMode,
		extendSelect,
		NO_SELECTION,
		pruneSelection,
		rangeSelect,
		selectedIn,
		toggleSelect,
		type Selection
	} from '../lib/space-select';
	import { groupSortOf, noteActivity, parseSortMode, sortGroup, type SortMode } from '../lib/space-sort';
	import {
		activeBlockedAgents,
		blockedAgents,
		workingAgents,
		focusSpace,
		jumpToAgent,
		navError,
		activeWorkingAgents
	} from '../lib/navigate';
	import { countBySession } from '../lib/other-sessions';
	import OtherSessions from './OtherSessions.svelte';
	import { filterGroups } from '../lib/search';
	import {
		activeSpaceCwd,
		clampWidth,
		filterByStatus,
		spaceName,
		type StatusFilter
	} from '../lib/sidebar';
	import {
		active,
		collapsed,
		prefs,
		seenMap,
		sessions,
		setGroupSort,
		setSidebarMode,
		setSidebarWidth,
		sidebarWidth,
		toggleCollapsed,
		updatePrefs,
		views
	} from '../lib/stores';
	import type { SessionView, Workspace } from '../lib/types';
	import { effectiveMode, storedMode } from '../lib/studio-mode';
	import { STUDIO_FILTERS, type StudioFilter } from '../lib/studio-sidebar';
	import { teamFeature } from '../lib/studio-store';
	import { quotaRows } from '../lib/quota';
	import { gateUsage } from '../lib/gates';
	import QuotaList from './QuotaList.svelte';
	import StudioRoster from './StudioRoster.svelte';
	import ApprovalList from './ApprovalList.svelte';
	import { approvals } from '../lib/approvals-store';
	import AgentList from './AgentList.svelte';
	import FavoritesList from './FavoritesList.svelte';
	import SpaceGroup from './SpaceGroup.svelte';
	import type { SpaceActions } from './SpaceItem.svelte';
	import WorktreeForm from './WorktreeForm.svelte';
	import ReminderForm from './ReminderForm.svelte';
	import RemindersList from './RemindersList.svelte';
	import { reminderForm } from '../lib/reminders';
	import { formTarget, openQueueForm, queue, queueBadge, queuePanelOpen } from '../lib/queue';

	const FILTERS: { id: StatusFilter; label: string }[] = [
		{ id: 'all', label: 'Semua' },
		{ id: 'active', label: 'Aktif' },
		{ id: 'blocked', label: 'Butuh kamu' }
	];

	let query = $state('');
	const badge = $derived(queueBadge($queue.tasks, $active));
	const otherBlocked = $derived(countBySession($blockedAgents, $active));
	const otherWorking = $derived(countBySession($workingAgents, $active));
	const sum = (c: { count?: number }[]) => c.reduce((a, x) => a + (x.count ?? 0), 0);
	let filter = $state<StatusFilter>('all');
	let studioFilter = $state<StudioFilter>('all');
	let showWorktreeForm = $state(false);
	/** Space the worktree form branches from; null = the focused space. */
	let worktreeFrom = $state<string | null>(null);
	let renamingId = $state<string | null>(null);
	let createError = $state('');
	let creating = $state(false);
	let searchEl: HTMLInputElement;
	let worktreeBtn = $state<HTMLButtonElement | null>(null);
	let windowWidth = $state(0);
	// Stored width, held to half the window when the window is narrow.
	const width = $derived(clampWidth($sidebarWidth, windowWidth / $uiZoom));

	async function closeWorktreeForm() {
		showWorktreeForm = false;
		worktreeFrom = null;
		await tick();
		worktreeBtn?.focus();
	}

	const session = $derived($active);
	const view = $derived(session ? ($views[session] ?? null) : null);
	const groups = $derived(view ? groupSpaces(view.workspaces) : []);
	const shown = $derived(view ? filterByStatus(filterGroups(groups, query, view, $branches), filter) : []);
	// One description per space per view update, not per render.
	const descriptions = $derived(
		view ? new Map(view.workspaces.map((w) => [w.id, spaceDescription(w, view)])) : new Map()
	);
	const collapsedKeys = $derived(new Set(session ? ($collapsed[session] ?? []) : []));
	// A search or status filter shows every match, whatever the collapse state.
	const ignoreCollapse = $derived(query.trim() !== '' || filter !== 'all');
	const activeId = $derived(view?.focusedWorkspaceId ?? null);
	const mode = $derived(effectiveMode(storedMode($prefs.sidebarMode, session), $teamFeature));
	const studio = $derived(mode === 'studio');
	const studioCwd = $derived(view ? activeSpaceCwd(view) : null);
	const studioIgnoreCollapse = $derived(query.trim() !== '' || studioFilter !== 'all');

	const describe = (w: Workspace) => descriptions.get(w.id) ?? w.label;
	const formWorkspace = $derived(worktreeFrom ?? activeId);

	// Stable while unrelated prefs (seen markers) change, so items are not re-rendered.
	// A plain-space color whose space is in another folder is hidden, not dropped.
	const colorMap = $derived(
		visibleColors({ colors: $prefs.colors, colorPaths: $prefs.colorPaths ?? {} }, $views)
	);
	const favSpaces = $derived($prefs.favoriteSpaces);
	// One scan per view or seen change, not one per space item.
	const unseenIds = $derived(
		session && view ? unseenWorkspaces(session, view.panes, $seenMap) : new Set<string>()
	);
	const favIds = $derived(session ? favoriteIds(favSpaces, session, view ?? undefined) : new Set<string>());
	const favDone = $derived.by(() => {
		const out = new Map<string, boolean>();
		if (!session || !view) return out;
		for (const w of view.workspaces) {
			const d = isDoneFav(favSpaces, session, view, w);
			if (d !== null) out.set(w.id, d);
		}
		return out;
	});

	// "Aktivitas terakhir": when each space last changed status or got focus, per session
	// (memory only). One pass per view update, no polling.
	let activity = $state<Record<string, Record<string, number>>>({});
	let lastViews: Record<string, SessionView> = {};
	$effect(() => {
		const all = $views;
		untrack(() => {
			let next = activity;
			const now = Date.now();
			for (const [name, v] of Object.entries(all)) {
				const prev = next[name] ?? {};
				const upd = noteActivity(prev, lastViews[name], v, now);
				if (upd !== prev) next = { ...next, [name]: upd };
			}
			lastViews = all;
			if (next !== activity) activity = next;
		});
	});

	const groupSortMap = $derived($prefs.groupSort);
	const sortModeOf = (key: string): SortMode =>
		session ? groupSortOf(groupSortMap, session, key) : 'herdr';
	/** Groups as shown: filtered, then each sorted by its own mode (GUI view only). */
	const sorted = $derived.by(() => {
		const ctx = { activity: (session && activity[session]) || {}, unseen: unseenIds };
		return shown.map((g) => sortGroup(g, sortModeOf(g.key), ctx));
	});

	// Checkouts of the active session: watched for HEAD changes, branch read once.
	const wtPathsKey = $derived(
		[...new Set((view?.workspaces ?? []).flatMap((w) => (w.worktree ? [w.worktree.checkoutPath] : [])))].join('\n')
	);
	$effect(() => {
		const key = wtPathsKey;
		untrack(() => {
			const paths = key ? key.split('\n') : [];
			api.watchHeads(paths).catch((e) => console.error('watch_heads', e));
			syncWatched(paths);
		});
	});
	// A newly focused space gets a fresh read, in case a change was missed.
	const focusedPath = $derived(
		view?.workspaces.find((w) => w.id === activeId)?.worktree?.checkoutPath ?? null
	);
	// After a short dwell, and only when the HEAD watcher has not reported it recently.
	const branchRefresh = focusRefresher();
	$effect(() => {
		const path = focusedPath;
		untrack(() => branchRefresh.focus(path));
	});

	/** Runs a menu action; a failure becomes a toast. */
	async function attempt(fn: () => Promise<unknown>) {
		try {
			await fn();
		} catch (e) {
			toast(api.errorText(e));
		}
	}

	/** `place` is the space folder for a `ws:` key (see refreshColors). */
	function setColor(key: string, pick: string, place: string | null = null) {
		// Read fresh: a bulk colour change calls this once per key in a row.
		const cur = get(prefs);
		const colors = { ...cur.colors };
		const colorPaths = { ...cur.colorPaths };
		if (pick === 'none') delete colors[key];
		else colors[key] = Number(pick);
		if (pick === 'none' || !place) delete colorPaths[key];
		else colorPaths[key] = place;
		updatePrefs({ colors, colorPaths });
	}

	const BRANCH_TIMEOUT_MS = 2000;

	const branchTimers = new Set<ReturnType<typeof setTimeout>>();
	function focusApprovalPane(sess: string, paneId: string) {
		const p = $views[sess]?.panes.find((x) => x.id === paneId);
		if (p) jumpToAgent({ session: sess, workspaceId: p.workspaceId, paneId });
	}

	onDestroy(() => {
		branchRefresh.cancel();
		branchTimers.forEach(clearTimeout);
		branchTimers.clear();
	});

	/** Branch of a checkout, or null when unknown or slower than 2 s. */
	function branchOf(path: string): Promise<string | null> {
		let timer: ReturnType<typeof setTimeout> | undefined;
		const timeout = new Promise<null>((r) => {
			timer = setTimeout(() => r(null), BRANCH_TIMEOUT_MS);
			branchTimers.add(timer);
		});
		return Promise.race([api.gitBranch(path).catch(() => null), timeout]).finally(() => {
			clearTimeout(timer);
			if (timer !== undefined) branchTimers.delete(timer);
		});
	}

	// The menu opens at once; the branch fills the header when git answers.
	function spaceMenuAt(ws: Workspace, at: { x: number; y: number }) {
		if (!session || !view) return;
		const s = session;
		const favorite = favIds.has(ws.id);
		const done = isDoneFav(favSpaces, s, view, ws);
		const queueable = formTarget(view, ws.id) !== null;
		const build = (branch: string | null) =>
			spaceMenu(ws, { branch, favorite, colorIndex: colorOf(colorMap, s, ws), queueable, done });
		const path = ws.worktree?.checkoutPath;
		const first = build(path ? ($branches[path] ?? null) : null);
		openMenu(first, at, (id) => onSpacePick(s, ws, id));
		if (path) {
			branchOf(path).then((branch) => {
				if (branch) updateOpenMenu(first, build(branch));
			});
		}
	}

	/** Space ids in list order, as shown (collapsed groups keep only their main checkout). */
	const groupOrders = $derived(
		new Map(
			sorted.map((g) => {
				const closed = !ignoreCollapse && collapsedKeys.has(g.key);
				const ids = g.main ? [g.main.id] : [];
				if (!closed) ids.push(...g.worktrees.map((w) => w.id), ...g.others.map((w) => w.id));
				return [g.key, ids] as const;
			})
		)
	);
	const visibleIds = $derived([...groupOrders.values()].flat());
	const orderOf = (key: string) => groupOrders.get(key) ?? [];

	// Multi-selection (spec point 29): one group at a time, only visible spaces.
	let sel = $state<Selection>(NO_SELECTION);
	const selSet = $derived(new Set(sel.ids));
	const NONE = new Set<string>();
	const isMac = typeof navigator !== 'undefined' && navigator.platform.startsWith('Mac');
	const groupKeyOf = (ws: Workspace) => ws.worktree?.repoKey ?? '';
	$effect(() => {
		void session;
		untrack(() => (sel = NO_SELECTION));
	});
	$effect(() => {
		const live = new Set(visibleIds);
		untrack(() => {
			const next = pruneSelection(sel, live);
			if (next !== sel) sel = next;
		});
	});
	const clearSelection = () => (sel = NO_SELECTION);
	let listEl = $state<HTMLUListElement | null>(null);
	/** After a close or worktree removal: where focus goes once the space is gone. */
	let focusAfterGone: { gone: string; next: string | null } | null = null;

	function rememberNeighbour(id: string) {
		const i = visibleIds.indexOf(id);
		const next = i < 0 ? null : (visibleIds[i + 1] ?? visibleIds[i - 1] ?? null);
		focusAfterGone = { gone: id, next };
	}

	$effect(() => {
		const v = view;
		const f = focusAfterGone;
		if (!f || !v || v.workspaces.some((w) => w.id === f.gone)) return;
		focusAfterGone = null;
		tick().then(() => {
			// Only when focus was lost with the removed item, never stolen from elsewhere.
			const cur = document.activeElement;
			if (cur && cur !== document.body) return;
			const btn = f.next
				? listEl?.querySelector<HTMLElement>(`[data-ws="${CSS.escape(f.next)}"]`)
				: null;
			(btn ?? listEl)?.focus();
		});
	});

	function focusItem(id: string) {
		listEl?.querySelector<HTMLElement>(`[data-ws="${CSS.escape(id)}"]`)?.focus();
	}

	/** Movable ids of group `key` in server order (the main checkout stays pinned). */
	function membersOf(key: string): string[] | null {
		if (!view) return null;
		const g = groupSpaces(view.workspaces).find((x) => x.key === key);
		return g ? [...g.worktrees, ...g.others].map((w) => w.id) : null;
	}

	/** herdr call moving `ids` of group `key` (server order, spec point 12). */
	function planFor(key: string, ids: string[], where: MoveWhere) {
		const members = membersOf(key);
		if (!view || !members) return null;
		return planMove(view.workspaces.map((w) => w.id), members, ids, where);
	}

	function runMove(key: string, ids: string[], where: MoveWhere) {
		const s = session;
		if (!s) return;
		if (sortModeOf(key) !== 'herdr') {
			toast(SORT_FIRST);
			return;
		}
		const plan = planFor(key, ids, where);
		// No optimistic reorder: the list follows herdr's snapshot.
		if (plan) attempt(() => api.herdrCall(s, plan.method, plan.params));
	}

	// Drag & drop reorder (Jira style). Pointer events, not HTML5 drag: the window takes
	// OS file drops, which turns page drag events off. Window listeners live only from a
	// press to its release; the visuals are classes set on the items, no reactive state.
	type Press = {
		ws: Workspace;
		key: string;
		x: number;
		y: number;
		lastX: number;
		lastY: number;
		pointerId: number;
		el: HTMLElement;
		started: boolean;
		cancelled: boolean;
		ids: string[];
		groupEl: Element | null;
		ghost: HTMLElement | null;
		plan: MovePlan | null;
		position: number;
		marked: Element[];
		scrollFrame: number;
	};
	let press: Press | null = null;
	let scrollEl = $state<HTMLDivElement | null>(null);
	let announce = $state('');

	const itemLi = (id: string) =>
		listEl?.querySelector(`[data-ws="${CSS.escape(id)}"]`)?.closest('li') ?? null;

	/** The group's movable ids as shown (main checkout excluded). */
	function dragVisible(key: string): string[] {
		const members = new Set(membersOf(key) ?? []);
		return orderOf(key).filter((id) => members.has(id));
	}

	function onPress(ws: Workspace, e: PointerEvent) {
		if (e.button !== 0 || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
		if (press || renamingId) return;
		press = {
			ws,
			key: groupKeyOf(ws),
			x: e.clientX,
			y: e.clientY,
			lastX: e.clientX,
			lastY: e.clientY,
			pointerId: e.pointerId,
			el: e.currentTarget as HTMLElement,
			started: false,
			cancelled: false,
			ids: [],
			groupEl: null,
			ghost: null,
			plan: null,
			position: 0,
			marked: [],
			scrollFrame: 0
		};
		window.addEventListener('pointermove', onDragMove);
		window.addEventListener('pointerup', onDragUp);
		window.addEventListener('pointercancel', onDragCancel);
		window.addEventListener('lostpointercapture', onDragLost);
		window.addEventListener('blur', onDragBlur);
		window.addEventListener('keydown', onDragKey, true);
	}

	function startDrag(p: Press): boolean {
		const v = view;
		if (!v) return false;
		const order = orderOf(p.key);
		const mainIds = new Set(sorted.flatMap((g) => (g.main ? [g.main.id] : [])));
		const ids = dragIds(sel, p.key, p.ws.id, order);
		const reason = dragBlockedReason({
			pressed: p.ws.id,
			ids,
			groupOf: (id) => {
				const w = v.workspaces.find((x) => x.id === id);
				return w ? groupKeyOf(w) : undefined;
			},
			mainIds,
			sort: sortModeOf(p.key)
		});
		// The tooltip says why (SORT_FIRST and the like); the press stays a click.
		if (reason) return false;
		const members = new Set(membersOf(p.key) ?? []);
		p.ids = ids.filter((id) => members.has(id));
		if (p.ids.length === 0) return false;
		p.started = true;
		getSelection()?.removeAllRanges();
		p.groupEl = p.el.closest('ul');
		try {
			p.el.setPointerCapture(p.pointerId);
		} catch {
			// Pointer already gone: the window listeners still end the drag.
		}
		for (const id of p.ids) itemLi(id)?.classList.add('dnd-dragged');
		document.body.classList.add('dnd-active');
		const names = p.ids.map((id) => {
			const w = v.workspaces.find((x) => x.id === id);
			return w ? spaceName(w) : id;
		});
		// Outside the zoomed UI so it can sit at viewport pixels; the inner box zooms.
		const ghost = document.createElement('div');
		ghost.className = 'dnd-ghost';
		const inner = document.createElement('div');
		inner.className = 'dnd-ghost-box';
		inner.style.setProperty('zoom', String(scaleFor(p.el)));
		inner.textContent = ghostLabel(names);
		ghost.appendChild(inner);
		document.body.appendChild(ghost);
		p.ghost = ghost;
		return true;
	}

	function clearMarks(p: Press) {
		for (const el of p.marked) el.classList.remove('dnd-before', 'dnd-after');
		p.marked = [];
	}

	/** Recomputes the drop target for pointer y; marks the insertion line. */
	function updateTarget(p: Press, x: number, y: number) {
		clearMarks(p);
		p.plan = null;
		const v = view;
		const box = p.groupEl ? viewportRect(p.groupEl) : null;
		const side = scrollEl ? viewportRect(scrollEl) : null;
		if (!v || !box || y < box.top || y > box.bottom || (side && (x < side.left || x > side.right))) return;
		const visible = dragVisible(p.key);
		const lis = visible.map(itemLi);
		const rects = lis.map((li) => (li ? viewportRect(li) : { top: y, bottom: y }));
		const slot = slotAt(y, rects);
		const members = membersOf(p.key) ?? [];
		p.plan = planDrop(v.workspaces.map((w) => w.id), members, visible, p.ids, slot);
		if (!p.plan) return;
		const pinned = sorted.find((g) => g.key === p.key)?.main ? 1 : 0;
		p.position = dropPosition(visible, p.ids, slot, pinned);
		const target = slot < lis.length ? lis[slot] : lis[lis.length - 1];
		if (target) {
			target.classList.add(slot < lis.length ? 'dnd-before' : 'dnd-after');
			p.marked.push(target);
		}
	}

	function autoScroll() {
		const p = press;
		if (!p || !p.started || p.cancelled || !scrollEl) return;
		p.scrollFrame = 0;
		const r = viewportRect(scrollEl);
		const step = autoScrollStep(p.lastY, r);
		if (step === 0) return;
		const before = scrollEl.scrollTop;
		scrollEl.scrollTop += step;
		if (scrollEl.scrollTop !== before) updateTarget(p, p.lastX, p.lastY);
		p.scrollFrame = requestAnimationFrame(autoScroll);
	}

	function onDragMove(e: PointerEvent) {
		const p = press;
		if (!p || e.pointerId !== p.pointerId || p.cancelled) return;
		// The release happened elsewhere (outside the window, over a native menu): no pointerup came.
		if (e.buttons === 0) {
			p.cancelled = true;
			endPress();
			return;
		}
		if (!p.started) {
			if (!pastThreshold(e.clientX - p.x, e.clientY - p.y)) return;
			if (!startDrag(p)) {
				endPress();
				return;
			}
		}
		e.preventDefault();
		p.lastX = e.clientX;
		p.lastY = e.clientY;
		if (p.ghost) p.ghost.style.transform = `translate(${e.clientX + 12}px, ${e.clientY + 8}px)`;
		updateTarget(p, e.clientX, e.clientY);
		if (!p.scrollFrame) p.scrollFrame = requestAnimationFrame(autoScroll);
	}

	/** Drops the drag visuals; the press itself may still be held. */
	function clearDrag(p: Press) {
		clearMarks(p);
		if (p.scrollFrame) cancelAnimationFrame(p.scrollFrame);
		p.scrollFrame = 0;
		for (const id of p.ids) itemLi(id)?.classList.remove('dnd-dragged');
		p.ghost?.remove();
		p.ghost = null;
		document.body.classList.remove('dnd-active');
	}

	function endPress() {
		const p = press;
		press = null;
		window.removeEventListener('pointermove', onDragMove);
		window.removeEventListener('pointerup', onDragUp);
		window.removeEventListener('pointercancel', onDragCancel);
		window.removeEventListener('lostpointercapture', onDragLost);
		window.removeEventListener('blur', onDragBlur);
		window.removeEventListener('keydown', onDragKey, true);
		if (!p) return;
		clearDrag(p);
		if (p.started) {
			try {
				p.el.releasePointerCapture(p.pointerId);
			} catch {
				// Already released.
			}
			// The release still clicks the item: that click must not switch space.
			const eat = (ev: Event) => {
				ev.stopPropagation();
				ev.preventDefault();
			};
			window.addEventListener('click', eat, { capture: true, once: true });
			setTimeout(() => window.removeEventListener('click', eat, { capture: true }), 0);
		}
	}

	function onDragUp(e: PointerEvent) {
		const p = press;
		if (!p || e.pointerId !== p.pointerId) return;
		const s = session;
		// The list may have moved under a still pointer: aim again before reading the plan.
		if (p.started && !p.cancelled) updateTarget(p, p.lastX, p.lastY);
		const plan = p.started && !p.cancelled ? p.plan : null;
		const position = p.position;
		endPress();
		if (!plan || !s) return;
		// One call per drop; no optimistic reorder: the list follows herdr's snapshot.
		api.herdrCall(s, plan.method, plan.params).then(
			async () => {
				// Cleared first so the same text is read again on the next drop.
				announce = '';
				await tick();
				announce = movedText(position);
			},
			(err) => toast(api.errorText(err))
		);
	}

	function onDragCancel(e: PointerEvent) {
		if (press && e.pointerId === press.pointerId) {
			press.cancelled = true;
			endPress();
		}
	}

	/** Capture lost without a pointerup (onDragUp ends the press first when there was one). */
	function onDragLost(e: PointerEvent) {
		if (press && e.pointerId === press.pointerId) {
			press.cancelled = true;
			endPress();
		}
	}

	function onDragBlur() {
		if (press) {
			press.cancelled = true;
			endPress();
		}
	}

	function onDragKey(e: KeyboardEvent) {
		const p = press;
		// Before the drag starts, Esc keeps its usual meaning (clear the selection).
		if (!p || !p.started || p.cancelled || e.key !== 'Escape') return;
		e.preventDefault();
		e.stopPropagation();
		// Keep eating the release click; only the visuals go now.
		p.cancelled = true;
		p.plan = null;
		clearDrag(p);
	}

	onDestroy(() => {
		if (press) {
			press.cancelled = true;
			endPress();
		}
	});

	function rememberNeighbourOf(ids: string[]) {
		const gone = new Set(ids);
		const last = visibleIds.indexOf(ids[ids.length - 1]);
		const after = visibleIds.slice(last + 1).find((id) => !gone.has(id));
		const before = visibleIds.slice(0, Math.max(0, last)).filter((id) => !gone.has(id)).pop();
		focusAfterGone = { gone: ids[ids.length - 1], next: after ?? before ?? null };
	}

	function bulkMenuAt(at: { x: number; y: number }) {
		const s = session;
		const v = view;
		const key = sel.group;
		if (!s || !v || key === null) return;
		const ids = selectedIn(sel, key, orderOf(key));
		const spaces = ids.flatMap((id) => v.workspaces.find((w) => w.id === id) ?? []);
		if (spaces.length === 0) return;
		const colorsOf = new Set(spaces.map((w) => colorOf(colorMap, s, w)));
		const g = groupSpaces(v.workspaces).find((x) => x.key === key);
		const picked = new Set(ids);
		const before = [...(g?.worktrees ?? []), ...(g?.others ?? [])]
			.filter((w) => !picked.has(w.id) && planFor(key, ids, { kind: 'before', id: w.id }))
			.map((w) => ({ id: w.id, label: spaceName(w) }));
		const model = bulkSpaceMenu(spaces, {
			allFavorite: spaces.every((w) => favIds.has(w.id)),
			locked: lockedNames(s, spaces),
			colorIndex: colorsOf.size === 1 ? [...colorsOf][0] : null,
			move: {
				herdrOrder: sortModeOf(key) === 'herdr',
				top: !!planFor(key, ids, { kind: 'top' }),
				bottom: !!planFor(key, ids, { kind: 'bottom' }),
				before
			}
		});
		openMenu(model, at, (id) => onBulkPick(s, key, spaces, id));
	}

	function onBulkPick(s: string, key: string, spaces: Workspace[], id: string) {
		const v = $views[s];
		if (!v) return;
		const ids = spaces.map((w) => w.id);
		if (id.startsWith('color:')) {
			const pick = id.slice(6);
			const seen = new Set<string>();
			for (const w of spaces) {
				const k = colorKey(s, w);
				if (seen.has(k)) continue;
				seen.add(k);
				setColor(k, pick, k.startsWith('ws:') ? placeOf(v, w) : null);
			}
			return;
		}
		if (id === 'agentRef:read' || id === 'agentRef:send') {
			void copySpacesRef(s, v, ids, id === 'agentRef:read' ? 'read' : 'send');
			return;
		}
		if (id.startsWith('moveBefore:')) {
			runMove(key, ids, { kind: 'before', id: id.slice(11) });
			return;
		}
		switch (id) {
			case 'favorite':
			case 'unfavorite': {
				const want = id === 'favorite';
				let favs = favSpaces;
				for (const w of spaces) {
					if (favIds.has(w.id) !== want) favs = toggleFavorite(favs, s, w, placeOf(v, w), v);
				}
				updatePrefs({ favoriteSpaces: favs });
				break;
			}
			case 'copyIds':
				void copyIds(ids);
				break;
			case 'moveTop':
				runMove(key, ids, { kind: 'top' });
				break;
			case 'moveBottom':
				runMove(key, ids, { kind: 'bottom' });
				break;
			case 'close':
				attempt(() => closeSpaces(s, spaces));
				break;
			case 'removeWorktrees':
				attempt(() => removeWorktrees(s, spaces));
				break;
		}
	}

	/** Names of the spaces in `spaces` that are favorites whose work is not done. */
	function lockedNames(s: string, spaces: Workspace[]): string[] {
		return spaces.filter((w) => isLockedFav(favSpaces, s, $views[s], w)).map(spaceName);
	}

	/** Toast and true when a favorite in `spaces` is not done: close and remove stop there. */
	function refuseLocked(s: string, spaces: Workspace[]): boolean {
		const names = lockedNames(s, spaces);
		if (names.length === 0) return false;
		toast(`${FAV_LOCKED}: ${names.join(', ')}`);
		return true;
	}

	async function closeSpaces(s: string, spaces: Workspace[]) {
		if (refuseLocked(s, spaces)) return;
		const v = $views[s];
		const working = spaces.reduce((n, w) => n + (v ? (closeSpaceNeedsConfirm(v, w.id)?.working ?? 0) : 0), 0);
		const n = spaces.length;
		const ok = await askConfirm({
			title: `Tutup ${n} space?`,
			body: closeBody(working),
			detail: spaces.map(spaceName).join('\n'),
			confirmLabel: `Tutup ${n} space`,
			danger: true
		});
		if (!ok) return;
		sel = NO_SELECTION;
		rememberNeighbourOf(spaces.map((w) => w.id));
		const r = await runSequential(spaces, (w) => api.herdrCall(s, 'workspace.close', { workspace_id: w.id }));
		if (r.failed) {
			focusAfterGone = null;
			toast(stoppedText(r.done, n, spaceName(r.failed.item), api.errorText(r.failed.error)));
		}
	}

	async function removeWorktrees(s: string, spaces: Workspace[]) {
		if (refuseLocked(s, spaces)) return;
		const list = spaces.filter((w) => w.worktree?.isLinkedWorktree);
		if (list.length !== spaces.length || list.length === 0) return;
		const n = list.length;
		const ask = askConfirmLive({
			title: `Hapus ${n} worktree?`,
			body: 'Folder worktree berikut akan dihapus dan space-nya ditutup.',
			detail: list.map((w) => w.worktree!.checkoutPath).join('\n'),
			status: 'Memeriksa perubahan…',
			confirmLabel: `Hapus ${n} worktree`,
			danger: true,
			checkbox: { label: 'Paksa hapus (force)', checked: false }
		});
		settleLimited(list, 4, (w) => api.gitDirty(w.worktree!.checkoutPath)).then((res) => {
			const dirty = list.filter((_, i) => res[i].status === 'fulfilled' && (res[i] as PromiseFulfilledResult<boolean>).value);
			const bad = list.filter((_, i) => res[i].status === 'rejected');
			ask.update({ status: undefined, warning: dirtyWarning(dirty.map(spaceName), bad.map(spaceName)) });
		});
		const ok = await ask.answer;
		if (!ok) return;
		sel = NO_SELECTION;
		rememberNeighbourOf(list.map((w) => w.id));
		const r = await runSequential(list, (w) =>
			api.herdrCall(s, 'worktree.remove', { workspace_id: w.id, force: ok.checked })
		);
		if (r.failed) {
			focusAfterGone = null;
			toast(stoppedText(r.done, n, spaceName(r.failed.item), api.errorText(r.failed.error)));
		}
	}

	function sortMenuAt(g: Group, at: { x: number; y: number }) {
		const s = session;
		if (!s) return;
		openMenu(sortMenu(sortModeOf(g.key)), at, (id) => {
			if (id.startsWith('sort:')) setGroupSort(s, g.key, parseSortMode(id.slice(5)));
		});
	}

	function onSpaceKey(ws: Workspace, e: KeyboardEvent): boolean {
		const key = groupKeyOf(ws);
		if (e.key === 'Escape') {
			if (sel.ids.length === 0) return false;
			sel = NO_SELECTION;
			return true;
		}
		if (e.code === 'Space' && e.ctrlKey && !e.altKey && !e.shiftKey) {
			sel = toggleSelect(sel, key, ws.id);
			return true;
		}
		const arrow = e.key === 'ArrowUp' || e.key === 'ArrowDown';
		if (arrow && !e.shiftKey && !e.altKey && !e.ctrlKey && !e.metaKey) {
			// Plain arrows walk the visible spaces, across groups.
			const i = visibleIds.indexOf(ws.id);
			const next = visibleIds[i + (e.key === 'ArrowUp' ? -1 : 1)];
			if (i >= 0 && next) focusItem(next);
			return i >= 0;
		}
		if (arrow && e.shiftKey && !e.ctrlKey && !e.metaKey) {
			const dir = e.key === 'ArrowUp' ? -1 : 1;
			if (e.altKey) {
				const block = sel.ids.includes(ws.id) ? sel.ids : [ws.id];
				runMove(key, block, { kind: dir < 0 ? 'up' : 'down' });
				return true;
			}
			const r = extendSelect(sel, key, orderOf(key), ws.id, dir);
			sel = r.sel;
			if (r.focus) focusItem(r.focus);
			return true;
		}
		return false;
	}

	function onSpacePick(s: string, ws: Workspace, id: string) {
		const v = $views[s];
		if (!v) return;
		if (id.startsWith('color:')) {
			const key = colorKey(s, ws);
			setColor(key, id.slice(6), key.startsWith('ws:') ? placeOf(v, ws) : null);
			return;
		}
		if (id === 'agentRef:read' || id === 'agentRef:send') {
			void copyAgentRef({ kind: 'space', session: s, view: v, workspaceId: ws.id }, id === 'agentRef:read' ? 'read' : 'send');
			return;
		}
		const path = spacePath(v, ws);
		switch (id) {
			case 'copySpaceId':
				void copyId(ws.id);
				break;
			case 'favorite':
			case 'unfavorite':
				spaceActions.toggleFavorite(ws);
				break;
			case 'markDone':
			case 'markActive':
				updatePrefs({ favoriteSpaces: setFavDone(favSpaces, s, ws.id, id === 'markDone') });
				break;
			case 'rename':
				renamingId = ws.id;
				break;
			case 'newTab':
				attempt(() => api.herdrCall(s, 'tab.create', { workspace_id: ws.id, focus: true }));
				break;
			case 'queue':
				if (!openQueueForm(v, ws.id)) toast('Space ini belum punya folder untuk task');
				break;
			case 'copyPath':
				if (!path) toast('Path space tidak diketahui');
				else attempt(async () => {
					await writeText(path);
					toast('Path disalin');
				});
				break;
			case 'openFolder':
				if (!path) toast('Path space tidak diketahui');
				else attempt(() => api.openPath(path));
				break;
			case 'close':
				attempt(() => closeSpace(s, ws));
				break;
			case 'removeWorktree':
				attempt(() => removeWorktree(s, ws));
				break;
		}
	}

	async function closeSpace(s: string, ws: Workspace) {
		if (refuseLocked(s, [ws])) return;
		const v = $views[s];
		const need = v ? closeSpaceNeedsConfirm(v, ws.id) : null;
		if (need) {
			const ok = await askConfirm({
				title: `Tutup space ${spaceName(ws)}?`,
				body: `${need.working} agent masih bekerja. Agent di space ini akan berhenti.`,
				confirmLabel: 'Tutup space',
				danger: true
			});
			if (!ok) return;
		}
		rememberNeighbour(ws.id);
		try {
			await api.herdrCall(s, 'workspace.close', { workspace_id: ws.id });
		} catch (e) {
			focusAfterGone = null;
			throw e;
		}
	}

	async function removeWorktree(s: string, ws: Workspace) {
		if (!ws.worktree) return;
		if (refuseLocked(s, [ws])) return;
		const path = ws.worktree.checkoutPath;
		// The dialog opens at once; the uncommitted-changes check fills in when git answers.
		const ask = askConfirmLive({
			title: `Hapus worktree ${spaceName(ws)}?`,
			body: 'Folder worktree ini akan dihapus dan space-nya ditutup.',
			detail: path,
			status: 'Memeriksa perubahan…',
			confirmLabel: 'Hapus worktree',
			danger: true,
			checkbox: { label: 'Paksa hapus (force)', checked: false }
		});
		api.gitDirty(path).then(
			(dirty) =>
				ask.update({
					status: undefined,
					warning: dirty ? 'Ada perubahan yang belum di-commit. Perubahan itu akan hilang.' : undefined
				}),
			(e) => ask.update({ status: undefined, warning: `Status git tidak bisa dibaca: ${api.errorText(e)}` })
		);
		const ok = await ask.answer;
		if (!ok) return;
		rememberNeighbour(ws.id);
		try {
			await api.herdrCall(s, 'worktree.remove', { workspace_id: ws.id, force: ok.checked });
		} catch (e) {
			focusAfterGone = null;
			throw e;
		}
	}

	function groupMenuAt(g: Group, at: { x: number; y: number }) {
		if (!session) return;
		const s = session;
		const first = g.main ?? g.worktrees[0];
		const colorIndex = g.key !== '' && first ? colorOf(colorMap, s, first) : null;
		const model = groupMenu(g, { collapsed: collapsedKeys.has(g.key), colorIndex });
		openMenu(model, at, (id) => {
			if (id === 'toggle') toggleCollapsed(s, g.key);
			else if (id.startsWith('color:')) setColor(`repo:${g.key}`, id.slice(6));
			else if (id === 'newWorktree' && first) {
				worktreeFrom = first.id;
				showWorktreeForm = true;
			} else if (id === 'newTeam' && first && view) {
				const cwd = spacePath(view, first);
				if (cwd) onNewTeam?.(cwd);
				else toast('Folder grup tidak diketahui');
			}
		});
	}

	const spaceActions: SpaceActions = {
		select: (ws, e) => {
			const key = groupKeyOf(ws);
			const mode = clickMode(e, isMac);
			if (mode === 'toggle') sel = toggleSelect(sel, key, ws.id);
			else if (mode === 'range') sel = rangeSelect(sel, key, orderOf(key), ws.id, activeId);
			else {
				sel = NO_SELECTION;
				select(ws);
			}
		},
		press: (ws, e) => onPress(ws, e),
		key: (ws, e) => onSpaceKey(ws, e),
		menu: (ws, at) => {
			if (usesBulkMenu(sel.ids, ws.id)) bulkMenuAt(at);
			else {
				sel = NO_SELECTION;
				spaceMenuAt(ws, at);
			}
		},
		startRename: (ws) => (renamingId = ws.id),
		cancelRename: () => (renamingId = null),
		toggleFavorite: (ws) => {
			if (session && view) {
				updatePrefs({ favoriteSpaces: toggleFavorite(favSpaces, session, ws, placeOf(view, ws), view) });
			}
		},
		commitRename: async (ws, value) => {
			const s = session;
			const v = s ? $views[s] : null;
			if (!s || !v || value.trim() === ws.label) {
				renamingId = null;
				return;
			}
			const params = renameParams('workspace', ws.id, value, { autoName: spaceAutoName(v, ws) });
			// Cleared with no known auto name, or no change: nothing to send.
			if (params.label === '' || params.label === ws.label) {
				renamingId = null;
				return;
			}
			await api.herdrCall(s, 'workspace.rename', params);
			renamingId = null;
		}
	};

	export async function focusSearch() {
		await tick();
		searchEl?.focus();
		searchEl?.select();
	}

	function onSearchKey(e: KeyboardEvent) {
		if (e.key === 'Escape' && query) {
			e.preventDefault();
			query = '';
		}
	}

	function select(ws: Workspace) {
		if (session) focusSpace(session, ws.id);
	}

	/** Opens the worktree form from the focused space. */
	export function openWorktreeForm() {
		worktreeFrom = null;
		showWorktreeForm = true;
	}

	export const createSpace = () => newSpace();

	async function newSpace() {
		if (!session || !view) return;
		const cwd = activeSpaceCwd(view) ?? $sessions.find((s) => s.name === session)?.dir ?? null;
		creating = true;
		createError = '';
		try {
			const params: Record<string, unknown> = { focus: true };
			if (cwd) params.cwd = cwd;
			await api.herdrCall(session, 'workspace.create', params);
		} catch (e) {
			createError = api.errorText(e);
		} finally {
			creating = false;
		}
	}

	// Which window edge the sidebar sits on; the handle is on the inner side.
	const { edge = 'left', onNewTeam }: { edge?: 'left' | 'right'; onNewTeam?: (cwd: string) => void } = $props();

	import { dragDelta, scaleFor, viewportRect } from '../lib/uiscale';
	import { uiZoom } from '../lib/zoom';

	// Resize handle: pointer drag or arrow keys.
	let drag: { x: number; w: number } | null = null;

	function onHandleDown(e: PointerEvent) {
		drag = { x: e.clientX, w: width };
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
	}
	function onHandleMove(e: PointerEvent) {
		if (drag) setSidebarWidth(
				clampWidth(drag.w + resizeDelta(edge, dragDelta(e.clientX - drag.x, $uiZoom)), windowWidth / $uiZoom)
			);
	}
	function onHandleUp() {
		drag = null;
	}
	function onHandleKey(e: KeyboardEvent) {
		const step = resizeDelta(edge, e.key === 'ArrowLeft' ? -16 : e.key === 'ArrowRight' ? 16 : 0);
		if (!step) return;
		e.preventDefault();
		setSidebarWidth(clampWidth(width + step, windowWidth / $uiZoom));
	}
</script>

<svelte:window bind:innerWidth={windowWidth} />

<aside class="sidebar" class:right={edge === 'right'} style:width="{width}px" aria-label="Sidebar">
	<div class="scroll" bind:this={scrollEl}>
		{#if $teamFeature && session}
			<div class="mode" role="group" aria-label="Mode sidebar">
				<button type="button" class="mode-btn" aria-pressed={!studio} onclick={() => setSidebarMode(session, 'default')}>Default</button>
				<button type="button" class="mode-btn" aria-pressed={studio} onclick={() => setSidebarMode(session, 'studio')}>Studio</button>
			</div>
		{/if}
		<div class="search">
			<HugeiconsIcon icon={Search01Icon} size={16} strokeWidth={1.8} />
			<input
				bind:this={searchEl}
				bind:value={query}
				type="search"
				placeholder={studio ? 'Cari tim, persona, tugas' : 'Cari space'}
				aria-label={studio ? 'Cari tim, persona, tugas' : 'Cari space'}
				autocomplete="off"
				spellcheck="false"
				onkeydown={onSearchKey}
			/>
		</div>

		{#if !studio}<FavoritesList />{/if}
		{#if session && studio}
			<h2 class="title">Tim · {session}</h2>
			<div class="filters" role="group" aria-label="Filter status">
				{#each STUDIO_FILTERS as f (f.id)}
					<button class="chip" class:on={studioFilter === f.id} aria-pressed={studioFilter === f.id} onclick={() => (studioFilter = f.id)}>{f.label}</button>
				{/each}
			</div>
			{#if $navError}<p class="error" role="alert">{$navError}</p>{/if}
			<StudioRoster
				{session}
				{view}
				{query}
				filter={studioFilter}
				ignoreCollapse={studioIgnoreCollapse}
				canNewTeam={studioCwd !== null}
				onNewTeam={() => studioCwd && onNewTeam?.(studioCwd)}
			/>
		{:else if session}
			<h2 class="title">Space · {session}</h2>

			<div class="filters" role="group" aria-label="Filter status">
				{#each FILTERS as f (f.id)}
					<button
						class="chip"
						class:on={filter === f.id}
						aria-pressed={filter === f.id}
						onclick={() => (filter = f.id)}
					>
						{f.label}
					</button>
				{/each}
			</div>

			{#if $navError}<p class="error" role="alert">{$navError}</p>{/if}

			{#if !view}
				<p class="empty">Menunggu data session…</p>
			{:else if sorted.length === 0}
				<p class="empty">{query.trim() ? 'Tidak ada space yang cocok' : 'Tidak ada space'}</p>
			{:else}
				<ul class="groups" aria-label="Space" tabindex="-1" bind:this={listEl}>
					{#each sorted as group, index (group.key)}
						<SpaceGroup
							{group}
							{index}
							collapsed={!ignoreCollapse && collapsedKeys.has(group.key)}
							{describe}
							{activeId}
							{renamingId}
							onToggle={(key) => toggleCollapsed(session, key)}
							onMenu={groupMenuAt}
							{session}
							colors={colorMap}
							{favIds}
							{favDone}
							{unseenIds}
							selectedIds={sel.group === group.key ? selSet : NONE}
							sortMode={sortModeOf(group.key)}
							onSort={sortMenuAt}
							onClearSelection={clearSelection}
							actions={spaceActions}
						/>
					{/each}
				</ul>
			{/if}

			{#if view}
				<div class="create">
					<button class="add" onclick={newSpace} disabled={creating}>
						<HugeiconsIcon icon={PlusSignIcon} size={16} strokeWidth={1.8} />
						Space
					</button>
					<button
						bind:this={worktreeBtn}
						class="add"
						onclick={() => {
							showWorktreeForm = !showWorktreeForm;
							worktreeFrom = null;
						}}
						aria-expanded={showWorktreeForm}
						disabled={!activeId}
					>
						<HugeiconsIcon icon={PlusSignIcon} size={16} strokeWidth={1.8} />
						Worktree
					</button>
				</div>
				{#if createError}<p class="error" role="alert">{createError}</p>{/if}
				{#if showWorktreeForm && formWorkspace}
					{#key formWorkspace}
						<WorktreeForm {session} workspaceId={formWorkspace} onDone={closeWorktreeForm} />
					{/key}
				{/if}
			{/if}
		{/if}

		<AgentList title="Agent butuh kamu" status="blocked" rows={$activeBlockedAgents} onPick={jumpToAgent} showSession={false} others={otherBlocked} othersLabel="{sum(otherBlocked)} butuh kamu di sesi lain" />
		{#if $approvals.length > 0}
			<ApprovalList entries={$approvals} compact onFocusPane={focusApprovalPane} />
		{/if}
		{#if studio}<QuotaList rows={quotaRows($gateUsage)} />{/if}
		<AgentList title="Sedang jalan" status="working" rows={$activeWorkingAgents} onPick={jumpToAgent} showSession={false} others={otherWorking} othersLabel="{sum(otherWorking)} jalan di sesi lain" />

		{#if $reminderForm}
			{#key $reminderForm.mode === 'edit' ? $reminderForm.id : 'new'}
				<ReminderForm
					id={$reminderForm.mode === 'edit' ? $reminderForm.id : null}
					onDone={() => reminderForm.set(null)}
				/>
			{/key}
		{/if}
		<RemindersList />
		<!-- Pengingat sits right under "Sedang jalan"; the queue entry closes the list. -->
		<div class="queue-row">
		<button
			class="queue"
			class:on={$queuePanelOpen}
			aria-pressed={$queuePanelOpen}
			onclick={() => queuePanelOpen.update((o) => !o)}
		>
			<span>Antrian</span>
			{#if badge && !badge.sessions}
				<span class={badge.kind}>{badge.text}</span>
			{/if}
			{#if $queue.paused}<span class="count">dijeda</span>{/if}
		</button>
		{#if badge?.sessions}
			<span class="other-badge"><OtherSessions text={badge.text} sessions={badge.sessions} /></span>
		{/if}
		</div>
	</div>

	<div class="sr-only" aria-live="polite">{announce}</div>

	<!-- A focusable separator is a widget (ARIA window splitter); Svelte's check treats it as static. -->
	<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
	<div
		class="handle"
		role="separator"
		aria-orientation="vertical"
		aria-label="Lebar sidebar"
		aria-valuemin={200}
		aria-valuemax={600}
		aria-valuenow={width}
		tabindex="0"
		onpointerdown={onHandleDown}
		onpointermove={onHandleMove}
		onpointerup={onHandleUp}
		onpointercancel={onHandleUp}
		onkeydown={onHandleKey}
	></div>
</aside>

<style>
	.sidebar {
		position: relative;
		display: flex;
		flex-shrink: 0;
		background: var(--chrome);
		border-right: 1px solid var(--line);
	}
	.sidebar.right {
		border-right: 0;
		border-left: 1px solid var(--line);
	}
	.scroll {
		flex: 1;
		min-width: 0;
		padding: 10px 8px 16px;
		overflow-y: auto;
		overflow-x: hidden;
		overflow-wrap: anywhere;
	}
	.search {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 0 8px;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: var(--bg);
		color: var(--dim);
	}
	.search:focus-within {
		outline: 2px solid var(--working);
		outline-offset: -1px;
	}
	.search input {
		flex: 1;
		min-width: 0;
		padding: 6px 0;
		border: 0;
		outline: 0;
		background: none;
		color: var(--text);
		font: inherit;
	}
	.title {
		margin: 12px 0 6px;
		padding: 0 6px;
		color: var(--dim);
		font-size: 12px;
		font-weight: 600;
		overflow-wrap: anywhere;
	}
	.filters {
		display: flex;
		flex-wrap: wrap;
		gap: 4px;
		margin: 0 0 8px;
		padding: 0 4px;
	}
	.mode {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 2px;
		margin-bottom: 8px;
		padding: 2px;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: var(--bg);
	}
	.mode-btn {
		padding: 5px 0;
		border: 0;
		border-radius: 4px;
		background: none;
		color: var(--dim);
		font: inherit;
		font-size: 12px;
		font-weight: 600;
		cursor: pointer;
	}
	.mode-btn:hover {
		color: var(--text);
	}
	.mode-btn[aria-pressed='true'] {
		background: var(--tab-active);
		color: var(--text);
	}
	.chip {
		padding: 2px 10px;
		border: 1px solid var(--line);
		border-radius: 999px;
		background: none;
		color: var(--dim);
		font: inherit;
		font-size: 12px;
		cursor: pointer;
	}
	.chip:hover {
		color: var(--text);
	}
	.chip.on {
		background: var(--tab-active);
		border-color: var(--tab-active);
		color: var(--text);
	}
	.groups {
		margin: 0;
		padding: 0;
	}
	.groups:focus-visible {
		outline: 2px solid var(--working);
		outline-offset: -2px;
	}
	.empty {
		margin: 4px 6px;
		color: var(--dim);
		font-size: 12px;
	}
	.error {
		margin: 4px 6px;
		color: var(--warn);
		font-size: 12px;
		overflow-wrap: anywhere;
	}
	.create {
		display: flex;
		flex-wrap: wrap;
		gap: 4px;
		margin-top: 6px;
	}
	.add {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		padding: 4px 10px;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--dim);
		font: inherit;
		font-weight: 500;
		cursor: pointer;
	}
	.add:hover:not(:disabled) {
		color: var(--text);
		background: var(--line);
	}
	.add:disabled {
		opacity: 0.5;
		cursor: default;
	}
	.queue {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 8px;
		width: 100%;
		margin-top: 12px;
		padding: 8px;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--text);
		font: inherit;
		font-weight: 600;
		text-align: left;
		cursor: pointer;
	}
	.queue-row {
		display: flex;
		align-items: center;
		gap: 4px;
		margin-top: 12px;
	}
	.queue-row .queue {
		flex: 1;
		width: auto;
		margin-top: 0;
	}
	.other-badge {
		padding-right: 8px;
		font-family: var(--mono);
	}
	.queue:hover,
	.queue.on {
		background: var(--tab-active);
	}
	.queue:focus-visible {
		outline: 2px solid var(--working);
		outline-offset: -2px;
	}
	.queue .badge {
		margin-left: auto;
		padding: 1px 7px;
		border-radius: 9px;
		background: var(--warn);
		color: #0b1410;
		font: 600 10.5px var(--mono);
	}
	.queue .count {
		margin-left: auto;
		color: var(--dim);
		font: 11px var(--mono);
	}
	/* Drag & drop reorder: classes set on space items while dragging. */
	.groups :global(li.dnd-dragged) {
		opacity: 0.4;
	}
	.groups :global(li.dnd-before),
	.groups :global(li.dnd-after) {
		position: relative;
	}
	.groups :global(li.dnd-before)::before,
	.groups :global(li.dnd-after)::after {
		content: '';
		position: absolute;
		left: 4px;
		right: 4px;
		height: 2px;
		border-radius: 1px;
		background: var(--working);
		pointer-events: none;
		z-index: 2;
	}
	.groups :global(li.dnd-before)::before {
		top: -1px;
	}
	.groups :global(li.dnd-after)::after {
		bottom: -1px;
	}
	:global(body.dnd-active),
	:global(body.dnd-active *) {
		cursor: grabbing !important;
		user-select: none;
	}
	:global(.dnd-ghost) {
		position: fixed;
		top: 0;
		left: 0;
		z-index: 1000;
		pointer-events: none;
	}
	:global(.dnd-ghost-box) {
		max-width: 240px;
		padding: 4px 10px;
		border: 1px solid var(--line);
		border-radius: 6px;
		background: var(--chrome);
		color: var(--text);
		font-size: 12px;
		font-weight: 600;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		box-shadow: 0 4px 12px rgb(0 0 0 / 0.3);
	}
	.handle {
		position: absolute;
		top: 0;
		right: -3px;
		bottom: 0;
		width: 6px;
		cursor: col-resize;
		z-index: 1;
		touch-action: none;
	}
	.sidebar.right .handle {
		right: auto;
		left: -3px;
	}
	.handle:hover,
	.handle:focus-visible {
		background: var(--working);
		opacity: 0.5;
		outline: 0;
	}
</style>
