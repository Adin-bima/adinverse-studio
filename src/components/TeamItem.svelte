<script lang="ts">
	import type { StudioBadge, StudioRow } from '../lib/studio-sidebar';

	let {
		row,
		active,
		msgMark,
		chip,
		onPick
	}: {
		row: StudioRow;
		active: boolean;
		msgMark: 'from' | 'to' | null;
		chip: string | null;
		onPick: (row: StudioRow) => void;
	} = $props();

	const BADGE: Record<StudioBadge, string> = {
		gagal: 'var(--danger)',
		'butuh kamu': 'var(--warn)',
		antre: 'var(--dim)',
		revisi: 'var(--low)',
		review: 'var(--st-review)',
		mulai: 'var(--dim)'
	};
</script>

<li class="item" class:nested={row.nested} data-pane={row.pane}>
	<button
		class="member"
		class:active
		class:from={msgMark === 'from'}
		class:to={msgMark === 'to'}
		onclick={() => onPick(row)}
	>
		<span class="marker {row.marker.kind}" class:auto={row.auto} aria-hidden="true"></span>
		<span class="text">
			<span class="name-row">
				<span class="name" class:strong={!row.nested}>{row.name}</span>
				{#if row.auto}<span class="auto-tag">AUTO</span>{/if}
				{#if row.badge}<span class="badge" style:color={BADGE[row.badge]}>{row.badge}</span>{/if}
				{#if chip}<span class="msg-chip">{chip}</span>{/if}
			</span>
			<span class="desc">{row.desc}</span>
			<span class="meta">{row.meta}</span>
		</span>
		<span class="sr-only">, {row.marker.text}</span>
	</button>
</li>

<style>
	.item {
		position: relative;
		list-style: none;
	}
	.item.nested {
		margin-left: 12px;
		border-left: 1px solid var(--line);
		padding-left: 4px;
	}
	.member {
		--item-bg: var(--chrome);
		display: flex;
		align-items: flex-start;
		gap: 8px;
		width: 100%;
		padding: 5px 22px 5px 8px;
		border: 0;
		border-radius: 6px;
		background: var(--item-bg);
		color: var(--text);
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.member:hover {
		--item-bg: var(--space-hover);
	}
	.member.active {
		--item-bg: var(--space-active);
	}
	.member:focus-visible {
		outline-offset: -2px;
	}
	.member .marker {
		margin-top: 6px;
	}
	.member .marker.auto {
		outline: 1px dashed var(--ok);
		outline-offset: 2px;
	}
	.text {
		display: flex;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.name-row {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 2px 6px;
	}
	.name {
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.name.strong {
		font-weight: 500;
	}
	.auto-tag {
		padding: 0 4px;
		border: 1px solid var(--ok);
		border-radius: 3px;
		color: var(--ok);
		font-size: 9.5px;
		font-weight: 600;
		letter-spacing: 0.04em;
	}
	.badge {
		font-size: 11px;
		font-weight: 600;
	}
	.desc {
		color: var(--dim);
		font-size: 12px;
		overflow-wrap: anywhere;
	}
	.meta {
		min-height: 14px;
		color: var(--dim);
		font-family: var(--mono);
		font-size: 11px;
		overflow-wrap: anywhere;
	}
	.msg-chip {
		color: var(--msg);
		font-family: var(--mono);
		font-size: 11px;
		animation: msg-chip-fade 2s forwards;
	}
	@keyframes msg-chip-fade {
		from {
			opacity: 1;
		}
		to {
			opacity: 0;
		}
	}
	.member.from {
		outline: 1.5px dashed var(--msg-faded);
		outline-offset: -3px;
	}
	.member.to {
		outline: 1.5px dashed var(--msg);
		outline-offset: -3px;
	}
</style>
