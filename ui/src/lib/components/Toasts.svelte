<script lang="ts">
	import { X } from '@lucide/svelte';
	import { toasts } from '#lib/toasts.svelte.js';
</script>

<div class="toasts" aria-live="polite">
	{#each toasts.items as toast (toast.id)}
		<div class={['toast', toast.kind]} role={toast.kind === 'error' ? 'alert' : 'status'}>
			<span>{toast.text}</span>
			<button
				class="btn ghost icon sm"
				aria-label="Dismiss"
				onclick={() => toasts.dismiss(toast.id)}
			>
				<X size={14} />
			</button>
		</div>
	{/each}
</div>

<style>
	.toasts {
		position: fixed;
		right: 16px;
		bottom: 16px;
		display: grid;
		gap: 8px;
		z-index: 50;
		max-width: min(420px, calc(100vw - 32px));
	}
	.toast {
		display: flex;
		gap: 12px;
		align-items: center;
		justify-content: space-between;
		padding: 8px 8px 8px 12px;
		border-radius: var(--radius);
		border: 1px solid var(--border);
		background: var(--bg-elev);
		box-shadow: var(--shadow-lg);
	}
	.ok {
		border-left: 4px solid var(--ok);
	}
	.error {
		border-left: 4px solid var(--bad);
	}
</style>
