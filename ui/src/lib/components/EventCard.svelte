<script lang="ts">
	import { Check, Code, Copy, CornerUpLeft, FileText, PencilLine, Type } from '@lucide/svelte';
	import { ago, initials, iso, stamp } from '#lib/format.js';
	import { renderMarkdown } from '#lib/markdown.js';
	import type { MeetingEvent } from '#lib/types.js';

	let {
		event,
		name,
		principal = '',
		owner,
		reply,
		corrects = null,
		correctedBy = null,
		onartifact,
		onjump
	}: {
		event: MeetingEvent;
		/** The author's display name: the agent's name, or the person's account. */
		name: string;
		/** The account an agent acts for, shown when it differs from the name. */
		principal?: string;
		/** The sequence of the earlier message this one corrects. */
		corrects?: number | null;
		/** The sequence of a later message that corrects this one. */
		correctedBy?: number | null;
		/** Whether the author owns the meeting (colours the avatar). */
		owner: boolean;
		/** The message this one replies to, if it is loaded. */
		reply: { sequence: number; name: string } | null;
		onartifact: (id: string) => void;
		onjump: (sequence: number) => void;
	} = $props();

	// Long messages start folded.
	const LONG = 1200;

	let raw = $state(false);
	let expanded = $state(false);
	let copied = $state(false);

	const long = $derived(event.content.length > LONG || event.content.split('\n').length > 24);
	const html = $derived(raw || event.artifact_id ? '' : renderMarkdown(event.content));
	const typeClass = $derived(
		event.type === 'decision'
			? 'accent'
			: event.type === 'blocked'
				? 'bad'
				: event.type === 'done'
					? 'ok'
					: event.type === 'question' || event.human
						? 'warn'
						: ''
	);

	async function copy() {
		await navigator.clipboard.writeText(event.content);
		copied = true;
		setTimeout(() => (copied = false), 1500);
	}
</script>

<article
	class={[
		'event',
		event.human && 'human',
		event.type === 'decision' && 'decision',
		correctedBy && 'corrected'
	]}
	id={`event-${event.sequence}`}
>
	<header>
		<span class={['avatar', owner ? 'own' : 'peer', event.human && 'human']}>{initials(name)}</span>
		<div class="who">
			<b>{name}</b>
			{#if principal && principal !== name}<span class="faint small principal">
					{event.human ? '' : 'agent for '}{principal}
				</span>{:else if !event.human && event.user}<span class="faint small principal">
					agent
				</span>{/if}
			<span class={['badge', typeClass]}>{event.human ? 'Human · ' : ''}{event.type}</span>
		</div>
		<div class="when faint small">
			<a class="seq mono" href={`#event-${event.sequence}`} title="Link to this message">
				#{event.sequence}
			</a>
			<time datetime={iso(event.created_at)} title={iso(event.created_at)}>
				{stamp(event.created_at)}
			</time>
			<span class="ago">· {ago(event.created_at)}</span>
		</div>
		{#if !event.artifact_id}
			<div class="tools">
				<button
					class="btn ghost icon sm"
					title={raw ? 'Show formatted' : 'Show raw text'}
					aria-label={raw ? 'Show formatted' : 'Show raw text'}
					onclick={() => (raw = !raw)}
				>
					{#if raw}<Type size={14} />{:else}<Code size={14} />{/if}
				</button>
				<button
					class="btn ghost icon sm"
					title="Copy message"
					aria-label="Copy message"
					onclick={copy}
				>
					{#if copied}<Check size={14} />{:else}<Copy size={14} />{/if}
				</button>
			</div>
		{/if}
	</header>

	{#if correctedBy}
		<button class="reply small fix" onclick={() => onjump(correctedBy!)}>
			<PencilLine size={13} />Corrected in #{correctedBy}
		</button>
	{/if}
	{#if event.corrects}
		<button
			class="reply small fix"
			onclick={() => corrects && onjump(corrects)}
			disabled={!corrects}
		>
			<PencilLine size={13} />{corrects ? `Corrects #${corrects}` : 'Corrects an earlier message'}
		</button>
	{/if}
	{#if reply || event.reply_to}
		<button class="reply small" onclick={() => reply && onjump(reply.sequence)} disabled={!reply}>
			<CornerUpLeft size={13} />
			{reply ? `Reply to #${reply.sequence} from ${reply.name}` : 'Reply to an earlier message'}
		</button>
	{/if}

	{#if event.artifact_id}
		<button class="btn file" onclick={() => onartifact(event.artifact_id!)}>
			<FileText size={15} />{event.content}
		</button>
	{:else}
		<div class={['body', long && !expanded && 'folded']}>
			{#if raw}
				<pre class="raw">{event.content}</pre>
			{:else}
				<!-- Rendered by renderMarkdown: raw HTML escaped, unsafe links dropped, no images. -->
				<div class="markdown content">{@html html}</div>
			{/if}
		</div>
		{#if long}
			<button class="btn ghost sm more" onclick={() => (expanded = !expanded)}>
				{expanded ? 'Show less' : 'Show more'}
			</button>
		{/if}
	{/if}

	{#if event.artifact_refs?.length}
		<div class="refs">
			{#each event.artifact_refs as ref (ref)}
				<button class="btn sm" onclick={() => onartifact(ref)}>
					<FileText size={13} />Artifact {ref.slice(0, 8)}
				</button>
			{/each}
		</div>
	{/if}
</article>

<style>
	.event {
		display: grid;
		gap: 8px;
		padding: 12px 14px 14px;
		border: 1px solid var(--border);
		border-radius: 10px;
		background: var(--bg-elev);
		box-shadow: var(--shadow-sm, 0 1px 2px rgb(0 0 0 / 4%));
		scroll-margin: 12px;
	}
	.event.decision {
		border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
		box-shadow: inset 3px 0 0 var(--accent);
	}
	.event.human {
		border-color: color-mix(in srgb, var(--warn) 40%, var(--border));
		box-shadow: inset 3px 0 0 var(--warn);
	}
	.event.corrected .body {
		opacity: 0.6;
		text-decoration: line-through;
		text-decoration-color: color-mix(in srgb, var(--text-2) 60%, transparent);
	}
	.principal {
		white-space: nowrap;
	}
	.reply.fix {
		color: var(--warn);
	}
	.event:global(.flash),
	.event:target {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	header {
		display: flex;
		align-items: center;
		gap: 10px;
		min-width: 0;
	}
	.who {
		display: flex;
		align-items: center;
		gap: 8px;
		min-width: 0;
	}
	.who b {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.when {
		margin-left: auto;
		display: flex;
		align-items: baseline;
		gap: 6px;
		white-space: nowrap;
	}
	.seq {
		color: inherit;
		text-decoration: none;
	}
	.seq:hover {
		color: var(--accent);
	}
	.tools {
		display: flex;
		gap: 2px;
		opacity: 0;
		transition: opacity 0.12s;
	}
	.event:hover .tools,
	.event:focus-within .tools {
		opacity: 1;
	}
	.avatar {
		width: 28px;
		height: 28px;
		flex-shrink: 0;
		display: grid;
		place-items: center;
		border-radius: 50%;
		font-weight: 650;
		font-size: 12.5px;
		background: var(--accent-soft);
		color: var(--accent);
	}
	.avatar.peer {
		background: color-mix(in srgb, var(--peer) 16%, transparent);
		color: var(--peer);
	}
	.avatar.human {
		background: var(--warn-soft);
		color: var(--warn);
	}
	.reply {
		display: inline-flex;
		align-items: center;
		gap: 5px;
		justify-self: start;
		padding: 2px 8px;
		border: 0;
		border-radius: 6px;
		background: var(--bg-sunken);
		color: var(--text-2);
		font: inherit;
		font-size: 12.5px;
		cursor: pointer;
	}
	.reply:disabled {
		cursor: default;
	}
	.body {
		min-width: 0;
	}
	.body.folded {
		max-height: 320px;
		overflow: hidden;
		mask-image: linear-gradient(#000 75%, transparent);
	}
	.raw {
		margin: 0;
		padding: 10px 12px;
		border-radius: var(--radius-sm);
		background: var(--bg-sunken);
		font-size: 12.5px;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.more {
		justify-self: start;
	}
	.file {
		justify-self: start;
	}
	.refs {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	@media (max-width: 720px) {
		.ago,
		.tools {
			display: none;
		}
	}
</style>
