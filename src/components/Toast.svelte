<script lang="ts">
	import { dismissToast, toasts } from '../lib/toast';
	import { zoomHint } from '../lib/zoom';
</script>

{#if $zoomHint}
	<div class="zoom-pill ui-zoom" role="status">{$zoomHint}</div>
{/if}
<div class="toasts ui-zoom" role="status" aria-live="polite">
	{#each $toasts as t (t.id)}
		<div class="toast">
			<span class="text">{t.text}</span>
			{#if t.action}
				{@const action = t.action}
				<button
					class="action"
					onclick={() => {
						dismissToast(t.id);
						action.run();
					}}
				>
					{action.label}
				</button>
			{/if}
		</div>
	{/each}
</div>

<style>
	.zoom-pill {
		position: fixed;
		top: 48px;
		left: 50%;
		transform: translateX(-50%);
		z-index: 60;
		padding: 4px 12px;
		border: 1px solid var(--line);
		border-radius: 999px;
		background: var(--tab-active);
		color: var(--text);
		font-size: 12px;
		box-shadow: 0 6px 18px rgb(0 0 0 / 0.4);
		pointer-events: none;
	}
	.toasts {
		position: fixed;
		right: 16px;
		bottom: 36px;
		z-index: 60;
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		gap: 6px;
		max-width: min(380px, calc(100vw - 32px));
		pointer-events: none;
	}
	.toast {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 8px 12px;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--tab-active);
		color: var(--text);
		box-shadow: 0 6px 18px rgb(0 0 0 / 0.4);
		overflow-wrap: anywhere;
		pointer-events: auto;
	}
	.text {
		min-width: 0;
	}
	.action {
		flex-shrink: 0;
		padding: 2px 8px;
		border: 0;
		border-radius: 4px;
		background: none;
		color: var(--working);
		font: inherit;
		font-weight: 600;
		cursor: pointer;
	}
	.action:hover {
		background: var(--line);
	}
</style>
