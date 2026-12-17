<script lang="ts">
	// The right-hand panel that artifacts and tracked items open in: resizable, closed by
	// Escape, and full width on small screens. The page leaves `width` free on wide screens.
	import type { Snippet } from 'svelte';
	import { X } from '@lucide/svelte';
	import { panelWidth, savePanelWidth } from '#lib/prefs.svelte.js';

	const MIN = 360;

	let {
		open = $bindable(false),
		width = $bindable(panelWidth()),
		label,
		title,
		icon,
		closeLabel = 'Close panel',
		focusKey = '',
		children
	}: {
		open?: boolean;
		width?: number;
		/** The panel's accessible name. */
		label: string;
		title: string;
		icon?: Snippet;
		closeLabel?: string;
		/** Focus the panel again whenever this changes (a different item opened). */
		focusKey?: string;
		children: Snippet;
	} = $props();

	let closeButton = $state<HTMLButtonElement>();

	$effect(() => {
		void focusKey;
		if (open) closeButton?.focus();
	});

	function resize(e: PointerEvent) {
		const handle = e.currentTarget as HTMLElement;
		handle.setPointerCapture(e.pointerId);
		const move = (m: PointerEvent) => {
			width = Math.min(Math.max(MIN, window.innerWidth - m.clientX), window.innerWidth - 320);
		};
		const up = () => {
			handle.removeEventListener('pointermove', move);
			handle.removeEventListener('pointerup', up);
			savePanelWidth(width);
		};
		handle.addEventListener('pointermove', move);
		handle.addEventListener('pointerup', up);
	}
</script>

<svelte:window
	onkeydown={(e) => {
		if (open && e.key === 'Escape' && !document.querySelector('dialog[open]')) open = false;
	}}
/>

{#if open}
	<aside class="panel" style:--panel-width="{width}px" aria-label={label}>
		<!-- svelte-ignore a11y_no_static_element_interactions -->
		<div class="grip" title="Drag to resize" onpointerdown={resize}></div>
		<header>
			<div class="title">
				{@render icon?.()}
				<h2>{title}</h2>
			</div>
			<button
				bind:this={closeButton}
				class="btn ghost icon sm"
				aria-label={closeLabel}
				onclick={() => (open = false)}
			>
				<X size={16} />
			</button>
		</header>
		{@render children()}
	</aside>
{/if}

<style>
	.panel {
		position: fixed;
		top: 0;
		right: 0;
		bottom: 0;
		z-index: 30;
		width: min(var(--panel-width), 100vw);
		display: flex;
		flex-direction: column;
		gap: 10px;
		padding: 14px 18px 16px;
		background: var(--bg-elev);
		border-left: 1px solid var(--border);
		box-shadow: var(--shadow-lg);
	}
	.grip {
		position: absolute;
		left: -3px;
		top: 0;
		bottom: 0;
		width: 6px;
		cursor: col-resize;
		touch-action: none;
	}
	.grip:hover {
		background: var(--accent-soft);
	}
	header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 8px;
	}
	.title {
		display: flex;
		align-items: center;
		gap: 8px;
		min-width: 0;
		color: var(--text-2);
	}
	h2 {
		font-size: 15px;
		color: var(--text);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	@media (max-width: 720px) {
		.panel {
			width: 100vw;
			padding: 12px;
		}
		.grip {
			display: none;
		}
	}
</style>
