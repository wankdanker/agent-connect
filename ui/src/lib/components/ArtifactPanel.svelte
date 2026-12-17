<script lang="ts">
	import { Check, Copy, Download, FileText, History } from '@lucide/svelte';
	import { dateTime, download } from '#lib/format.js';
	import { isMarkdown, renderMarkdown } from '#lib/markdown.js';
	import { toasts } from '#lib/toasts.svelte.js';
	import type { Artifact } from '#lib/types.js';
	import SidePanel from './SidePanel.svelte';

	let {
		artifact,
		open = $bindable(false),
		author = '',
		onrevision,
		width = $bindable(560)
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

	const markdown = $derived(!!artifact && isMarkdown(artifact.media_type, artifact.name));
	const html = $derived(markdown && artifact ? renderMarkdown(artifact.content) : '');

	// A different artifact starts in its preview.
	$effect(() => {
		void artifact?.artifact_id;
		view = 'preview';
		copied = false;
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
</script>

{#if artifact}
	<SidePanel
		bind:open
		bind:width
		label={`Artifact ${artifact.name}`}
		title={artifact.name}
		closeLabel="Close artifact"
		focusKey={artifact.artifact_id}
	>
		{#snippet icon()}<FileText size={16} />{/snippet}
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
	</SidePanel>
{/if}

<style>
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
	.content :global(.markdown) {
		padding: 4px 18px 16px;
	}
	footer {
		display: flex;
	}
</style>
