<script lang="ts">
	import { onMount } from 'svelte';
	import { HugeiconsIcon } from '@hugeicons/svelte';
	import { PlusSignIcon } from '@hugeicons/core-free-icons';
	import * as api from '../lib/api';
	import { gateUsage } from '../lib/gates';
	import { teamMenu } from '../lib/menus';
	import { askConfirm, openMenu } from '../lib/menu-store';
	import { CHIP_MS, FLIGHT_MS, LINGER_MS, chipsOf, motionMode, planFlight, rowMarks, rowsFromLayout, type Flight, type Phase, type RowPos } from '../lib/msg-flight';
	import { jumpToAgent } from '../lib/navigate';
	import { filterStudio, studioGroups, type StudioFilter, type StudioGroup, type StudioRow } from '../lib/studio-sidebar';
	import { personaLabels, teams } from '../lib/studio-store';
	import { collapsed, renderModeAtLaunch, toggleCollapsed } from '../lib/stores';
	import { toast } from '../lib/toast';
	import type { SessionView } from '../lib/types';
	import TeamGroup from './TeamGroup.svelte';
	import TeamModeDialog from './TeamModeDialog.svelte';

	let {
		session,
		view,
		query,
		filter,
		ignoreCollapse,
		onNewTeam,
		canNewTeam
	}: {
		session: string;
		view: SessionView | null;
		query: string;
		filter: StudioFilter;
		ignoreCollapse: boolean;
		onNewTeam: () => void;
		canNewTeam: boolean;
	} = $props();

	let now = $state(Date.now());
	let modeTeam = $state<api.Team | null>(null);
	onMount(() => {
		const t = setInterval(() => (now = Date.now()), 60_000);
		let off = false;
		let unlisten: (() => void) | null = null;
		api.onTeamMessage(onMessage).then((u) => (off ? u() : (unlisten = u)));
		return () => {
			off = true;
			unlisten?.();
			clearInterval(t);
			timers.forEach(clearTimeout);
			timers.clear();
		};
	});

	let root: HTMLElement | undefined = $state();
	type Live = { flight: Flight; phase: Phase };
	let live = $state<Live[]>([]);
	let nextId = 1;
	const timers = new Set<ReturnType<typeof setTimeout>>();

	function later(ms: number, fn: () => void) {
		const t = setTimeout(() => {
			timers.delete(t);
			fn();
		}, ms);
		timers.add(t);
	}
	const setPhase = (id: number, phase: Phase) => (live = live.map((l) => (l.flight.id === id ? { ...l, phase } : l)));
	const drop = (id: number) => (live = live.filter((l) => l.flight.id !== id));

	/** Row positions of every open team, measured once per event. */
	function measure(): Map<string, Map<string, RowPos>> {
		const out = new Map<string, Map<string, RowPos>>();
		for (const g of shown) {
			const ul = root?.querySelector<HTMLElement>(`ul.items[data-team="${CSS.escape(g.name)}"]`);
			if (!ul) continue;
			const names = new Map(g.rows.map((r) => [r.pane, r.name]));
			const items = [...ul.querySelectorAll<HTMLElement>('[data-pane]')].map((el) => ({
				pane: el.dataset.pane ?? '',
				top: el.offsetTop,
				height: el.offsetHeight,
				name: names.get(el.dataset.pane ?? '') ?? ''
			}));
			out.set(g.name, rowsFromLayout(items));
		}
		return out;
	}

	function onMessage(ev: api.TeamMessageEvent) {
		const rows = measure();
		const open = new Set(rows.keys());
		const motion = motionMode(window.matchMedia('(prefers-reduced-motion: reduce)').matches, $renderModeAtLaunch);
		const active = live.filter((l) => l.phase === 'fly').length;
		const flight = planFlight(ev, { session, mode: 'studio', openTeams: open, rows, motion, active }, nextId);
		if (!flight) return;
		nextId += 1;
		if (flight.motion === 'chip') {
			live = [...live, { flight, phase: 'chip' }];
			later(CHIP_MS, () => drop(flight.id));
		} else {
			live = [...live, { flight, phase: 'fly' }];
			later(FLIGHT_MS, () => {
				setPhase(flight.id, 'linger');
				later(LINGER_MS, () => drop(flight.id));
			});
		}
	}
	const marks = $derived(rowMarks(live));
	const chips = $derived(chipsOf(live));
	const flightsOf = (team: string) =>
		live.filter((l) => l.phase === 'fly' && l.flight.team === team).map((l) => l.flight);

	const all = $derived(studioGroups($teams, session, view, $gateUsage, $personaLabels, now));
	const shown = $derived(filterStudio(all, query, filter));
	const collapsedKeys = $derived(new Set($collapsed[session] ?? []));
	const activePane = $derived(view?.focusedPaneId ?? null);
	const searching = $derived(query.trim() !== '' || filter !== 'all');

	function pick(row: StudioRow) {
		jumpToAgent({ session, workspaceId: row.workspaceId, paneId: row.pane });
	}

	function menuAt(g: StudioGroup, at: { x: number; y: number }) {
		const team = $teams.find((t) => t.session === g.session && t.name === g.name);
		const model = teamMenu({ collapsed: collapsedKeys.has(g.key), name: g.name, mode: team?.mode ?? 'manual', paused: team?.paused === true });
		openMenu(model, at, async (id) => {
			if (id === 'toggle') toggleCollapsed(session, g.key);
			else if (id === 'mode' && team) {
				if (team.mode === 'manual') modeTeam = team;
				else await api.teamSetMode(team.session, team.name, 'manual', null).catch((e) => toast(api.errorText(e)));
			} else if (id === 'pause' && team) {
				const call = team.paused ? api.teamResume : api.teamPause;
				await call(team.session, team.name).catch((e) => toast(api.errorText(e)));
			}
			else if (id === 'closeTeam') {
				const ok = await askConfirm({
					title: `Tutup tim ${g.name}?`,
					body: `Tutup tim ${g.name}? Semua pane tim ditutup, folder hasil tetap.`,
					confirmLabel: 'Tutup tim',
					danger: true
				});
				if (!ok) return;
				try {
					await api.teamClose(session, g.name);
				} catch (e) {
					toast(api.errorText(e));
				}
			}
		});
	}
</script>

<div bind:this={root}>
{#if shown.length === 0}
	<p class="empty">{searching ? 'Tidak ada tim yang cocok' : 'Belum ada tim. Buat dengan + Tim.'}</p>
{:else}
	<ul class="groups" aria-label="Tim">
		{#each shown as group (group.key)}
			<TeamGroup
				{group}
				collapsed={!ignoreCollapse && collapsedKeys.has(group.key)}
				{activePane}
				onToggle={(key) => toggleCollapsed(session, key)}
				onMenu={menuAt}
				onPick={pick}
				flights={flightsOf(group.name)}
				{marks}
				{chips}
			/>
		{/each}
	</ul>
{/if}

<div class="create">
	<button
		class="add"
		onclick={onNewTeam}
		disabled={!canNewTeam}
		title={canNewTeam ? undefined : 'Fokuskan space dulu untuk memilih folder tim'}
	>
		<HugeiconsIcon icon={PlusSignIcon} size={16} strokeWidth={1.8} />
		Tim
	</button>
</div>
{#if modeTeam}
	<TeamModeDialog team={modeTeam} onClose={() => (modeTeam = null)} />
{/if}
</div>

<style>
	.groups {
		margin: 0;
		padding: 0;
	}
	.empty {
		margin: 4px 6px;
		color: var(--dim);
		font-size: 12px;
	}
	.create {
		display: flex;
		gap: 4px;
		flex-wrap: wrap;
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
</style>
