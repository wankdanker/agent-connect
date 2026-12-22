<script lang="ts">
	// A modal that slides in from the right as a full-height sheet, or, with `centered`, a
	// small centred dialog for confirmations. Either way it is a native <dialog>: focus stays
	// inside, Escape closes it, and the page behind is inert.
	import type { Snippet } from 'svelte';
	import { X } from '@lucide/svelte';

	let {
		open = $bindable(false),
		title,
		wide = false,
		centered = false,
		children,
		footer,
		onclose
	}: {
		open?: boolean;
		title: string;
		wide?: boolean;
		centered?: boolean;
		children: Snippet;
		footer?: Snippet;
		onclose?: () => void;
	} = $props();

	let el: HTMLDialogElement;

	$effect(() => {
		if (open && !el.open) el.showModal();
		else if (!open && el.open) el.close();
	});
</script>

<dialog
	bind:this={el}
	class:wide
	class:sheet={!centered}
	aria-label={title}
	onclose={() => {
		open = false;
		onclose?.();
	}}
>
	<header>
		<h2>{title}</h2>
		<button class="btn ghost icon sm" aria-label="Close dialog" onclick={() => (open = false)}>
			<X size={16} />
		</button>
	</header>
	<div class="body">{@render children()}</div>
	{#if footer}<footer>{@render footer()}</footer>{/if}
</dialog>

<style>
	dialog {
		width: min(480px, calc(100vw - 32px));
		max-height: calc(100vh - 48px);
		padding: 0;
		border: 1px solid var(--border);
		border-radius: 12px;
		background: var(--bg-elev);
		color: var(--text);
		box-shadow: var(--shadow-lg);
	}
	dialog.wide {
		width: min(760px, calc(100vw - 32px));
	}
	dialog.sheet[open] {
		display: flex;
		flex-direction: column;
	}
	dialog.sheet {
		inset: 0 0 0 auto;
		margin: 0;
		width: min(460px, 100vw);
		max-width: 100vw;
		height: 100dvh;
		max-height: 100dvh;
		border-width: 0 0 0 1px;
		border-radius: 0;
		animation: slide-in 0.18s ease-out;
	}
	dialog.sheet.wide {
		width: min(720px, 100vw);
	}
	dialog.sheet::backdrop {
		background: rgb(8 9 14 / 35%);
		backdrop-filter: none;
	}
	dialog.sheet header {
		padding: 16px 16px 12px 20px;
		border-bottom: 1px solid var(--border);
	}
	dialog.sheet .body {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		align-content: start;
		padding-top: 16px;
	}
	dialog.sheet footer {
		border-radius: 0;
	}
	@keyframes slide-in {
		from {
			transform: translateX(100%);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		dialog.sheet {
			animation: none;
		}
	}
	dialog::backdrop {
		background: rgb(8 9 14 / 55%);
		backdrop-filter: blur(3px);
	}
	header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		padding: 14px 16px 0 20px;
	}
	.body {
		padding: 14px 20px 20px;
		display: grid;
		gap: 14px;
	}
	footer {
		display: flex;
		justify-content: flex-end;
		gap: 8px;
		padding: 12px 20px;
		border-top: 1px solid var(--border);
		background: var(--bg-sunken);
		border-radius: 0 0 12px 12px;
	}
</style>
