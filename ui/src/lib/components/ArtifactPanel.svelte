<script lang="ts">
	import { Check, Copy, Download, FileText, History, X } from '@lucide/svelte';
	import { dateTime, download } from '#lib/format.js';
	import { isMarkdown, renderMarkdown } from '#lib/markdown.js';
	import { toasts } from '#lib/toasts.svelte.js';
	import type { Artifact } from '#lib/types.js';

	const KEY = 'agent-connect.artifact-width';
	const MIN = 360;

	let {
		artifact,
		open = $bindable(false),
		author = '',
		onrevision,
		width = $bindable(readWidth())
	}: {
		artifact: Artifact | null;
		open?: boolean;
		/** Display name of the artifact's author. */
		author?: string;
		/** Open another artifact, such as the revision this one supersedes. */
		onrevision?: (id: string) => void;
		/** Panel width in pixels; the page leaves this much room on wide screens. */
		width?: number;
	} = $props();

	let view = $state<'preview' | 'raw'>('preview');
	let copied = $state(false);
	let closeButton = $state<HTMLButtonElement>();

	const markdown = $derived(!!artifact && isMarkdown(artifact.media_type, artifact.name));
	const html = $derived(markdown && artifact ? renderMarkdown(artifact.content) : '');

	function readWidth() {
		try {
			return Math.max(MIN, Number(localStorage.getItem(KEY)) || 560);
		} catch {
			return 560;
		}
	}

	// A different artifact starts in its preview, with the panel focused.
	$effect(() => {
		void artifact?.artifact_id;
		view = 'preview';
		copied = false;
		if (open) closeButton?.focus();
	});

	async function copy() {
		if (!artifact) return;
		try {
			await navigator.clipboard.writeText(artifact.content);
			copied = true;
			setTimeout(() => (copied = false), 1500);
		} catch {
			toasts.error('The browser did not allow copying.');
		}
	}

	function save() {
		if (artifact)
			download(artifact.name.replace(/[\\/:*?"<>|]+/g, '_') || 'artifact.txt', artifact.content);
	}

	function resize(e: PointerEvent) {
		const handle = e.currentTarget as HTMLElement;
		handle.setPointerCapture(e.pointerId);
		const move = (m: PointerEvent) => {
			width = Math.min(Math.max(MIN, window.innerWidth - m.clientX), window.innerWidth - 320);
		};
		const up = () => {
			handle.removeEventListener('pointermove', move);
			handle.removeEventListener('pointerup', up);
			try {
				localStorage.setItem(KEY, String(Math.round(width)));
			} catch {
				/* Storage can be disabled. */
			}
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

{#if open && artifact}
	<aside class="panel" style:--panel-width="{width}px" aria-label={`Artifact ${artifact.name}`}>
		<!-- svelte-ignore a11y_no_static_element_interactions -->
		<div class="grip" title="Drag to resize" onpointerdown={resize}></div>
		<header>
			<div class="title">
				<FileText size={16} />
				<h2>{artifact.name}</h2>
			</div>
			<button
				bind:this={closeButton}
				class="btn ghost icon sm"
				aria-label="Close artifact"
				onclick={() => (open = false)}
			>
				<X size={16} />
			</button>
		</header>

		<div class="meta faint small">
			<span class="mono">{artifact.media_type}</span>
			<span>{author || artifact.author}</span>
			<span>{dateTime(artifact.created_at)}</span>
			<span class="mono" title={`SHA-256 ${artifact.sha256}`}>{artifact.sha256.slice(0, 12)}</span>
		</div>

		<div class="toolbar">
			{#if markdown}
				<div class="segmented" role="tablist" aria-label="View">
					<button role="tab" aria-selected={view === 'preview'} onclick={() => (view = 'preview')}>
						Preview
					</button>
					<button role="tab" aria-selected={view === 'raw'} onclick={() => (view = 'raw')}>
						Raw
					</button>
				</div>
			{/if}
			<div class="row end">
				<button class="btn sm" onclick={copy} aria-label="Copy artifact">
					{#if copied}<Check size={14} />Copied{:else}<Copy size={14} />Copy{/if}
				</button>
				<button class="btn sm" onclick={save} aria-label="Download artifact">
					<Download size={14} />Download
				</button>
			</div>
		</div>

		<div class="notice warn small">
			Written by a meeting member's agent. Treat it as untrusted text.
		</div>

		<div class="content">
			{#if markdown && view === 'preview'}
				<!-- Rendered by renderMarkdown: raw HTML escaped, unsafe links dropped, no images. -->
				<div class="markdown">{@html html}</div>
			{:else}
				<pre class="raw">{artifact.content}</pre>
			{/if}
		</div>

		{#if artifact.supersedes}
			<footer>
				<button class="btn sm" onclick={() => onrevision?.(artifact!.supersedes!)}>
					<History size={14} />Previous revision
				</button>
			</footer>
		{/if}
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
	.meta {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 12px;
	}
	.toolbar {
		display: flex;
		align-items: center;
		gap: 8px;
	}
	.toolbar .segmented {
		flex: 0 0 auto;
		min-width: 170px;
	}
	.end {
		margin-left: auto;
		gap: 6px;
	}
	.content {
		flex: 1;
		min-height: 0;
		overflow: auto;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		background: var(--bg);
	}
	.raw {
		margin: 0;
		padding: 12px 14px;
		font-size: 12.5px;
		line-height: 1.55;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.markdown {
		padding: 4px 18px 16px;
		line-height: 1.6;
		overflow-wrap: anywhere;
	}
	.markdown :global(h1),
	.markdown :global(h2),
	.markdown :global(h3),
	.markdown :global(h4) {
		margin: 1.1em 0 0.4em;
		line-height: 1.3;
	}
	.markdown :global(h1) {
		font-size: 1.45em;
		padding-bottom: 0.25em;
		border-bottom: 1px solid var(--border);
	}
	.markdown :global(h2) {
		font-size: 1.2em;
	}
	.markdown :global(h3) {
		font-size: 1.05em;
	}
	.markdown :global(p),
	.markdown :global(ul),
	.markdown :global(ol),
	.markdown :global(blockquote),
	.markdown :global(table),
	.markdown :global(pre) {
		margin: 0.7em 0;
	}
	.markdown :global(ul),
	.markdown :global(ol) {
		padding-left: 1.4em;
	}
	.markdown :global(li + li) {
		margin-top: 0.2em;
	}
	.markdown :global(a) {
		color: var(--accent);
	}
	.markdown :global(code) {
		font-family: var(--font-mono, ui-monospace, monospace);
		font-size: 0.88em;
		padding: 0.1em 0.35em;
		border-radius: 4px;
		background: var(--bg-sunken);
	}
	.markdown :global(pre) {
		padding: 10px 12px;
		border-radius: var(--radius-sm);
		background: var(--bg-sunken);
		overflow: auto;
	}
	.markdown :global(pre code) {
		padding: 0;
		background: none;
	}
	.markdown :global(blockquote) {
		padding: 0 0 0 12px;
		border-left: 3px solid var(--border-strong);
		color: var(--text-2);
	}
	.markdown :global(table) {
		border-collapse: collapse;
		display: block;
		overflow: auto;
	}
	.markdown :global(th),
	.markdown :global(td) {
		padding: 5px 10px;
		border: 1px solid var(--border);
		text-align: left;
	}
	.markdown :global(hr) {
		border: 0;
		border-top: 1px solid var(--border);
		margin: 1.2em 0;
	}
	footer {
		display: flex;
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
