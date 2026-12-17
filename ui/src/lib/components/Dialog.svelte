<script lang="ts">
	import type { Snippet } from 'svelte';
	import { X } from '@lucide/svelte';

	let {
		open = $bindable(false),
		title,
		wide = false,
		children,
		footer,
		onclose
	}: {
		open?: boolean;
		title: string;
		wide?: boolean;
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
