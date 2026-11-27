<script lang="ts">
	import { anchorBelow, openMenu } from '../lib/menu-store';
	import { existingSessions, sessionPickMenu, type SessionCount } from '../lib/other-sessions';
	import { openTab, sessions as listed } from '../lib/stores';

	let {
		text,
		sessions: wanted,
		onJump
	}: { text: string; sessions: SessionCount[]; /** Runs after a session was chosen. */ onJump?: () => void } = $props();

	const sessions = $derived(existingSessions(wanted, $listed.map((x) => x.name)));

	function jump(name: string) {
		openTab(name);
		onJump?.();
	}

	function click(e: MouseEvent) {
		if (sessions.length === 1) return jump(sessions[0].session);
		const at = e.currentTarget instanceof Element ? anchorBelow(e.currentTarget) : { x: e.clientX, y: e.clientY };
		openMenu(sessionPickMenu(sessions), at, jump);
	}
</script>

{#if sessions.length > 0}
	<button class="other" aria-label="Buka sesi lain" title="Buka sesi lain" onclick={click}>{text}</button>
{:else}
	<span class="other">{text}</span>
{/if}

<style>
	.other {
		padding: 0;
		border: 0;
		background: none;
		color: var(--dim);
		font: inherit;
		font-size: 12px;
		text-align: left;
	}
	button.other {
		cursor: pointer;
	}
	button.other:hover {
		color: var(--text);
		text-decoration: underline;
	}
	button.other:focus-visible {
		outline: 2px solid var(--working);
		outline-offset: 2px;
	}
</style>
