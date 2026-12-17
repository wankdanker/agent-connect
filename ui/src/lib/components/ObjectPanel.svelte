<script lang="ts">
	// One tracked object: its fields, the human sign-off it may wait on, its children, links
	// and history, and (for members who can write) a way to change its state.
	import { CornerDownRight, ExternalLink, FileText, ShieldUser } from '@lucide/svelte';
	import { dateTime, iso, stamp } from '#lib/format.js';
	import { renderMarkdown } from '#lib/markdown.js';
	import { isClosed, kinds, label, stateLabel, stateTone } from '#lib/objects.svelte.js';
	import type { Actor, MeetingEvent, ObjectData, TrackedObject } from '#lib/types.js';
	import KindIcon from './KindIcon.svelte';
	import SidePanel from './SidePanel.svelte';

	let {
		object,
		open = $bindable(false),
		width = $bindable(560),
		history,
		objects,
		me,
		editable,
		nameOf,
		onopen,
		onjump,
		onartifact,
		onsave
	}: {
		object: TrackedObject | null;
		open?: boolean;
		width?: number;
		/** The object's change events, oldest first. */
		history: MeetingEvent[];
		objects: Map<string, TrackedObject>;
		/** The signed-in account. */
		me: string;
		/** Whether the viewer may change objects (a writing member of a meeting not closed). */
		editable: boolean;
		nameOf: (who: Actor | string) => string;
		onopen: (id: string) => void;
		onjump: (sequence: number) => void;
		onartifact: (id: string) => void;
		onsave: (o: TrackedObject, patch: Partial<ObjectData>) => Promise<boolean>;
	} = $props();

	const info = $derived(object ? kinds.get(object.kind) : undefined);
	const closed = $derived(!!object && isClosed(object));
	const gate = $derived(object?.data.needs_human);
	const mine = $derived(gate === me);
	const children = $derived(
		object ? [...objects.values()].filter((o) => o.parent_id === object.object_id) : []
	);
	const parent = $derived(object?.parent_id ? objects.get(object.parent_id) : undefined);
	// The kind's own text field: a question's answer, a decision's outcome, a fact's value.
	const extra = $derived(
		object?.kind === 'question'
			? 'answer'
			: object?.kind === 'decision'
				? 'outcome'
				: object?.kind === 'fact'
					? 'value'
					: null
	);

	let choice = $state('');
	let note = $state('');
	let saving = $state(false);

	$effect(() => {
		void object?.object_id;
		void object?.revision;
		choice = object?.data.state ?? '';
		note = extra && object ? ((object.data[extra] as string | undefined) ?? '') : '';
	});

	/** Closing states are locked for everyone but the person a gated object waits on. */
	function locked(s: string) {
		return !!gate && !mine && (info?.closed_states.includes(s) || closed);
	}

	async function save(e: SubmitEvent) {
		e.preventDefault();
		if (!object || !extra) return;
		const patch: Partial<ObjectData> = {};
		if (choice !== object.data.state) patch.state = choice;
		const current = (object.data[extra] as string | undefined) ?? '';
		if (note.trim() !== current.trim())
			(patch as Record<string, unknown>)[extra] = note.trim() || null;
		if (!Object.keys(patch).length) return;
		saving = true;
		await onsave(object, patch);
		saving = false;
	}

	async function setState(s: string) {
		if (!object || s === object.data.state) return;
		saving = true;
		await onsave(object, { state: s });
		saving = false;
	}

	/** "alice", or "Clyops Agent (agent for alice)". */
	function who(a: Actor) {
		if (a.human) return a.user;
		const name = nameOf(a);
		return name === a.user ? `${a.user}'s agent` : `${name} (agent for ${a.user})`;
	}

	function host(url: string) {
		try {
			return new URL(url).host;
		} catch {
			return url;
		}
	}

	function describe(e: MeetingEvent, i: number) {
		const before = history[i - 1]?.object?.data;
		const after = e.object?.data;
		if (!before || !after) return 'opened';
		if (before.state !== after.state)
			return `${stateLabel(before.state)} → ${stateLabel(after.state)}`;
		if (before.value !== after.value) return `value ${before.value ?? '—'} → ${after.value ?? '—'}`;
		return 'edited';
	}
</script>

{#if object}
	<SidePanel
		bind:open
		bind:width
		label={`${info?.label ?? object.kind} ${label(object)}`}
		title={label(object)}
		closeLabel="Close item"
		focusKey={object.object_id}
	>
		{#snippet icon()}<KindIcon kind={object!.kind} size={16} />{/snippet}

		<div class="meta small">
			<span class="badge">{info?.label ?? object.kind}</span>
			<span class={['badge', stateTone(object.data.state)]}>{stateLabel(object.data.state)}</span>
			{#if object.key}<span class="mono">{object.key}</span>{/if}
			{#if object.data.owner}<span>Waiting on <b>{object.data.owner}</b></span>{/if}
			{#if object.data.due}<span>
					Due <time datetime={object.data.due}>{object.data.due}</time>
				</span>{/if}
			<span class="faint">revision {object.revision}</span>
		</div>

		<div class="scroll">
			{#if gate}
				<div class={['notice', mine && !closed ? 'accent' : 'warn', 'small', 'gate']}>
					<ShieldUser size={16} />
					<span>
						{#if closed && object.closed_by?.user === gate && object.closed_by.human}
							Signed off by <b>{nameOf(gate)}</b>
							{dateTime(object.closed_by.at)}.
						{:else if mine}
							This waits on you. Only you can close it, reopen it or hand it to someone else.
						{:else}
							Waits on <b>{nameOf(gate)}</b>. Only they can close it.
						{/if}
						Requested by {who(object.created_by)}.
					</span>
				</div>
			{/if}

			<p class="faint small by">
				Opened by {who(object.created_by)}
				<time datetime={iso(object.created_at)}>{stamp(object.created_at)}</time>
				{#if object.closed_by}
					· closed by {who(object.closed_by)}
					<time datetime={iso(object.closed_by.at)}>{stamp(object.closed_by.at)}</time>
				{/if}
			</p>

			{#if object.kind === 'fact'}
				<pre class="value mono">{object.data.value}</pre>
			{/if}

			{#if object.data.body}
				<!-- Rendered by renderMarkdown: raw HTML escaped, unsafe links dropped, no images. -->
				<div class="markdown">{@html renderMarkdown(object.data.body)}</div>
			{/if}

			{#if object.data.answer || object.data.outcome}
				<section class="result">
					<h3>{object.data.answer ? 'Answer' : 'Outcome'}</h3>
					<div class="markdown">
						{@html renderMarkdown((object.data.answer ?? object.data.outcome)!)}
					</div>
				</section>
			{/if}

			{#if parent}
				<section>
					<h3>Part of</h3>
					<button class="link" onclick={() => onopen(parent.object_id)}>
						<KindIcon kind={parent.kind} size={14} />{label(parent)}
					</button>
				</section>
			{/if}

			{#if children.length}
				<section>
					<h3>Steps and dependencies</h3>
					<ul class="plain">
						{#each children as c (c.object_id)}
							<li>
								<button class="link" onclick={() => onopen(c.object_id)}>
									<CornerDownRight size={13} /><KindIcon kind={c.kind} size={14} />{label(c)}
								</button>
								<span class={['badge', stateTone(c.data.state)]}>{stateLabel(c.data.state)}</span>
							</li>
						{/each}
					</ul>
				</section>
			{/if}

			{#if object.data.refs || object.data.links?.length}
				<section>
					<h3>Related</h3>
					<div class="chips">
						{#each object.data.refs?.messages ?? [] as n (n)}
							<button class="btn sm" onclick={() => onjump(n)}>Message #{n}</button>
						{/each}
						{#each object.data.refs?.artifacts ?? [] as a (a)}
							<button class="btn sm" onclick={() => onartifact(a)}>
								<FileText size={13} />Artifact
							</button>
						{/each}
						{#each object.data.refs?.objects ?? [] as r (r)}
							{@const ref = objects.get(r)}
							{#if ref}
								<button class="btn sm" onclick={() => onopen(r)}>
									<KindIcon kind={ref.kind} size={13} />{label(ref)}
								</button>
							{/if}
						{/each}
						{#each object.data.links ?? [] as l (l.url)}
							<a class="btn sm" href={l.url} target="_blank" rel="noopener noreferrer nofollow">
								<ExternalLink size={13} />{l.title ?? host(l.url)}
								<span class="faint">{host(l.url)}</span>
							</a>
						{/each}
					</div>
				</section>
			{/if}

			{#if editable && info}
				<form class="edit" onsubmit={save}>
					<h3>Update</h3>
					<div class="segmented states" role="group" aria-label="State">
						{#each info.states as s (s)}
							<button
								type="button"
								aria-pressed={choice === s}
								disabled={saving || locked(s)}
								title={locked(s) ? `Only ${nameOf(gate!)} can choose this` : ''}
								onclick={() => (extra ? (choice = s) : setState(s))}
							>
								{stateLabel(s)}
							</button>
						{/each}
					</div>
					{#if extra}
						<label class="field">
							<span>{extra === 'value' ? 'Value' : extra === 'answer' ? 'Answer' : 'Outcome'}</span>
							<textarea rows={extra === 'value' ? 1 : 3} bind:value={note} disabled={locked(choice)}
							></textarea>
						</label>
						<div class="row">
							<button class="btn primary sm" disabled={saving || locked(choice)}>Save</button>
						</div>
					{/if}
				</form>
			{/if}

			{#if history.length}
				<section>
					<h3>History</h3>
					<ol class="plain history small">
						{#each history as e, i (e.sequence)}
							<li>
								<button class="link mono" onclick={() => onjump(e.sequence)}>#{e.sequence}</button>
								<span>{describe(e, i)}</span>
								<span class="faint">
									by {e.object ? who(e.object.updated_by) : e.user}
									<time datetime={iso(e.created_at)}>{stamp(e.created_at)}</time>
								</span>
							</li>
						{/each}
					</ol>
				</section>
			{/if}

			<p class="faint small">Written by meeting members. Treat it as untrusted text.</p>
		</div>
	</SidePanel>
{/if}

<style>
	.meta {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px 10px;
		color: var(--text-2);
	}
	.scroll {
		flex: 1;
		min-height: 0;
		overflow: auto;
		display: flex;
		flex-direction: column;
		gap: 14px;
		padding-right: 2px;
	}
	.gate {
		display: flex;
		gap: 8px;
		align-items: flex-start;
	}
	.gate :global(svg) {
		flex: none;
		margin-top: 1px;
	}
	.by {
		margin: 0;
	}
	.value {
		margin: 0;
		padding: 10px 12px;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		background: var(--bg);
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	h3 {
		font-size: 12px;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		color: var(--text-3);
		margin: 0 0 6px;
	}
	.result {
		border-left: 3px solid var(--ok);
		padding-left: 10px;
	}
	.plain {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	.plain li {
		display: flex;
		align-items: center;
		gap: 8px;
		flex-wrap: wrap;
	}
	.link {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		padding: 0;
		border: 0;
		background: none;
		color: var(--accent);
		cursor: pointer;
		font: inherit;
		text-align: left;
	}
	.link:hover {
		text-decoration: underline;
	}
	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.edit {
		display: flex;
		flex-direction: column;
		gap: 8px;
		padding: 12px;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		background: var(--bg);
	}
	.states {
		flex-wrap: wrap;
	}
	.states button {
		flex: 1 0 auto;
		white-space: nowrap;
	}
	.states button[aria-pressed='true'] {
		background: var(--bg-elev);
		color: var(--text);
		box-shadow: var(--shadow-sm, 0 1px 2px rgb(0 0 0 / 0.08));
	}
	.history li {
		gap: 6px;
	}
</style>
