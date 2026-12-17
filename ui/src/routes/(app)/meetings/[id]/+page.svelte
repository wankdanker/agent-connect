<script lang="ts">
	import { tick, untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import {
		ArrowDown,
		ArrowDownUp,
		ArrowUp,
		ChevronsDown,
		ChevronsUp,
		Copy,
		Download,
		Pause,
		Play,
		Send,
		Settings2,
		Square,
		Trash2,
		Unplug,
		UserMinus,
		UserPlus,
		XCircle
	} from '@lucide/svelte';
	import { confirm } from '#lib/confirm.svelte.js';
	import {
		cap,
		dateTime,
		download,
		initials,
		iso,
		markdown,
		stamp,
		timeLeft
	} from '#lib/format.js';
	import { meetings } from '#lib/meetings.svelte.js';
	import { session } from '#lib/session.svelte.js';
	import { toasts } from '#lib/toasts.svelte.js';
	import type { Artifact, Export, Meeting, MeetingEvent } from '#lib/types.js';
	import CopyField from '#lib/components/CopyField.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Limits from '#lib/components/Limits.svelte';
	import ArtifactPanel from '#lib/components/ArtifactPanel.svelte';
	import EventCard from '#lib/components/EventCard.svelte';
	import { prefs, setPref } from '#lib/prefs.svelte.js';

	const id = $derived(page.params.id ?? '');

	let room = $state<Meeting | null>(null);
	let events = $state<MeetingEvent[]>([]);
	let missing = $state(false);
	let draft = $state('');
	let busy = $state(false);

	let manageOpen = $state(false);
	let inviteOpen = $state(false);
	let limitsOpen = $state(false);
	let artifact = $state<Artifact | null>(null);
	let artifactOpen = $state(false);
	let artifactWidth = $state(560);

	let inviteUrl = $state('');
	let inviteExpires = $state(0);
	let recipient = $state('');
	let role = $state<'participant' | 'observer'>('participant');

	let editMinutes = $state(60);
	let editMessages = $state(100);
	let editConsecutive = $state(10);

	const me = $derived(room?.members?.find((p) => p.user === session.user));
	const owner = $derived(room?.owner === session.user);
	const observer = $derived(me?.role === 'observer');
	const closed = $derived(room?.state === 'CLOSED');
	const byId = $derived(new Map(events.map((e) => [e.message_id, e])));
	const SYSTEM = new Set([
		'created',
		'accepted',
		'paused',
		'revoked',
		'pause',
		'resume',
		'close',
		'cancel_invites',
		'duration',
		'limits',
		'invite',
		'status'
	]);
	const tab = $derived(prefs.tab);
	const shown = $derived(
		events.filter(
			(e) => tab === 'Activity' || e.type === (tab === 'Artifacts' ? 'artifact' : 'decision')
		)
	);
	const ordered = $derived(prefs.sort === 'newest' ? [...shown].reverse() : shown);

	// The activity scrolls under a fixed header. While the reader is at the latest end
	// (bottom when oldest first, top when newest first) new events keep it there.
	let feed = $state<HTMLElement>();
	let pinned = $state(true);

	function atLatest() {
		if (!feed || feed.scrollHeight <= feed.clientHeight) return true;
		return prefs.sort === 'oldest'
			? feed.scrollHeight - feed.scrollTop - feed.clientHeight < 80
			: feed.scrollTop < 80;
	}

	function toLatest(behavior: ScrollBehavior = 'auto') {
		feed?.scrollTo({ top: prefs.sort === 'oldest' ? feed.scrollHeight : 0, behavior });
		pinned = true;
	}

	$effect(() => {
		void ordered.length;
		void prefs.sort;
		if (untrack(() => pinned)) void tick().then(() => toLatest());
	});

	function jump(sequence: number) {
		if (prefs.tab !== 'Activity') setPref('tab', 'Activity');
		void tick().then(() => {
			const el = document.getElementById(`event-${sequence}`);
			if (!el) return;
			el.scrollIntoView({ block: 'center', behavior: 'smooth' });
			el.classList.add('flash');
			setTimeout(() => el.classList.remove('flash'), 1600);
		});
	}
	const counts = $derived({
		Activity: events.length,
		Decisions: events.filter((e) => e.type === 'decision').length,
		Artifacts: events.filter((e) => e.type === 'artifact').length
	});

	async function load(meeting: string) {
		const status = await session.call<Meeting>('status', { meeting_id: meeting });
		if (meeting !== id) return;
		room = status;
		missing = false;
		let after = events.at(-1)?.sequence ?? 0;
		while (after < status.sequence) {
			const r = await session.call<{ events: MeetingEvent[] }>('read', {
				meeting_id: meeting,
				after_sequence: after
			});
			if (meeting !== id || !r.events.length) break;
			events = [...events, ...r.events];
			after = r.events.at(-1)!.sequence;
		}
	}

	// Reload from scratch when the meeting changes, then poll while visible.
	$effect(() => {
		const meeting = id;
		room = null;
		events = [];
		pinned = true;
		draft = '';
		missing = false;
		const tick = () => {
			if (document.visibilityState !== 'visible' || busy) return;
			load(meeting).catch((e) => {
				if (e?.status === 403 || e?.status === 404) missing = true;
			});
		};
		untrack(tick);
		const timer = setInterval(tick, 3000);
		return () => clearInterval(timer);
	});

	async function act(op: string, data: Record<string, unknown> = {}) {
		busy = true;
		try {
			const result = await session.call<Record<string, unknown>>(op, { meeting_id: id, ...data });
			await Promise.all([load(id), meetings.refresh()]);
			return result;
		} catch (e) {
			toasts.error(e);
			throw e;
		} finally {
			busy = false;
		}
	}

	async function send(e: SubmitEvent) {
		e.preventDefault();
		if (!draft.trim()) return;
		await act('human', { content: draft, client_message_id: crypto.randomUUID() }).catch(() => {});
		draft = '';
	}

	async function invite() {
		const r = await act('invite', { role, ...(recipient ? { recipient } : {}) }).catch(() => null);
		if (r) {
			inviteUrl = String(r.url);
			inviteExpires = Number(r.expires);
		}
	}

	function openLimits() {
		if (!room) return;
		editMinutes = room.minutes;
		editMessages = room.max_messages;
		editConsecutive = room.max_consecutive;
		limitsOpen = true;
	}

	async function saveLimits(e: SubmitEvent) {
		e.preventDefault();
		if (!room) return;
		await act('limits', {
			...(editMinutes !== room.minutes ? { minutes: editMinutes } : {}),
			messages: editMessages,
			consecutive: editConsecutive
		}).catch(() => {});
		limitsOpen = false;
	}

	async function openArtifact(artifactId: string) {
		try {
			artifact = await session.call<Artifact>('artifact_get', {
				meeting_id: id,
				artifact_id: artifactId
			});
			artifactOpen = true;
		} catch (e) {
			toasts.error(e);
		}
	}

	async function exportAs(format: 'json' | 'md') {
		try {
			const data = await session.call<Export>('export', { meeting_id: id });
			download(`${id}.${format}`, format === 'md' ? markdown(data) : JSON.stringify(data, null, 2));
		} catch (e) {
			toasts.error(e);
		}
	}

	async function release() {
		const ok = await confirm({
			title: 'Release your agent binding?',
			body: 'A different agent credential can then join this meeting for you. The old credential is not revoked.',
			action: 'Release binding'
		});
		if (!ok) return;
		await act('oauth/disconnect').catch(() => {});
		toasts.ok('Binding released');
	}

	async function revokeMember(user: string) {
		const ok = await confirm({
			title: `Remove ${user}?`,
			body: 'They lose access to this meeting and outstanding invitations are cancelled. What they already received stays with them.',
			action: 'Remove member',
			danger: true
		});
		if (ok) await act('revoke', { user }).catch(() => {});
	}

	async function closeMeeting() {
		const ok = await confirm({
			title: 'Close this meeting?',
			body: 'Agents can no longer post. The transcript is kept for the retention period. This cannot be undone.',
			action: 'Close meeting',
			danger: true
		});
		if (ok) {
			await act('close').catch(() => {});
			manageOpen = false;
		}
	}

	async function deleteMeeting() {
		const ok = await confirm({
			title: 'Delete this meeting?',
			body: 'The transcript and artifacts are erased for everyone. This cannot be undone.',
			action: 'Delete meeting',
			danger: true
		});
		if (!ok) return;
		await act('delete').catch(() => {});
		manageOpen = false;
		await goto(resolve('/(app)'));
	}

	function stateClass(state: string) {
		return state === 'OPEN' ? 'ok' : state === 'PAUSED' ? 'warn' : '';
	}

	/** Artifacts name their author by participant id. */
	function authorName(participant: string) {
		const p = room?.members?.find(
			(m) => m.participant_id === participant || m.user === participant
		);
		return p ? p.display_name || p.user : 'a former member';
	}

	function memberName(user: string) {
		return room?.members?.find((p) => p.user === user)?.display_name || user;
	}
</script>

<svelte:head><title>{room?.title ?? 'Meeting'} · Agent Connect</title></svelte:head>

{#if missing}
	<div class="page">
		<div class="notice bad">This meeting does not exist or you are no longer a member.</div>
	</div>
{:else if room}
	<div
		class={['meeting', artifactOpen && artifact && 'with-panel']}
		style:--panel-width="{artifactWidth}px"
	>
		<div class="top">
			<div class="page-head">
				<div class="title">
					<div class="row">
						<span class={['badge', stateClass(room.state)]}>
							<span class={['dot', stateClass(room.state)]}></span>{room.state}
						</span>
						<button
							class="btn ghost sm mono"
							title="Copy meeting ID"
							onclick={() =>
								navigator.clipboard.writeText(id).then(() => toasts.ok('Meeting ID copied'))}
						>
							<Copy size={13} />{id}
						</button>
					</div>
					<h1>{room.title}</h1>
					{#if prefs.details}<p class="goal prewrap muted">{room.goal}</p>{/if}
				</div>
				<div class="actions row">
					{#if owner && !closed}
						<button
							class="btn"
							disabled={busy}
							onclick={() => act(room?.state === 'OPEN' ? 'pause' : 'resume').catch(() => {})}
						>
							{#if room.state === 'OPEN'}<Pause size={15} />Pause{:else}<Play size={15} />Renew &
								resume{/if}
						</button>
						<button
							class="btn primary"
							onclick={() => {
								inviteUrl = recipient = '';
								inviteOpen = true;
							}}
						>
							<UserPlus size={15} />Invite
						</button>
					{/if}
					<button class="btn" onclick={() => (manageOpen = true)}>
						<Settings2 size={15} />Manage
					</button>
				</div>
			</div>

			{#if prefs.details}
				<div class="budget card">
					<div class="stat">
						<span class="label">Messages</span>
						<span class="value num">{room.used} / {cap(room.max_messages)}</span>
					</div>
					<div class="stat">
						<span class="label">In a row</span>
						<span class="value num">{room.streak} / {cap(room.max_consecutive)}</span>
					</div>
					<div class="stat">
						<span class="label">Time</span>
						<span class="value">{closed ? 'Closed' : timeLeft(room)}</span>
					</div>
					<div class="stat">
						<span class="label">Retention</span>
						<span class="value">{room.retention_days} days after close</span>
					</div>
					{#if owner && !closed}
						<button class="btn ghost sm edit" onclick={openLimits}>Edit limits</button>
					{/if}
				</div>

				<div class="members">
					{#each room.members ?? [] as p (p.participant_id)}
						{@const live = p.online && p.state !== 'offline'}
						<div
							class="member"
							title={`${p.display_name || p.user} (${p.role})${p.detail ? `: ${p.detail}` : ''} · read to #${p.through_sequence}`}
						>
							<span class={['avatar', p.role === 'owner' ? 'own' : 'peer']}>
								{initials(p.display_name || p.user)}
							</span>
							<b>{p.display_name || p.user}</b>
							<span class="badge">{p.role}</span>
							<span class="faint small state">
								<span class={['dot', live && 'ok']}></span>
								{live
									? p.state
									: 'agent offline' +
										(['done', 'blocked', 'finished'].includes(p.state) ? ` · ${p.state}` : '')}
								· read #{p.through_sequence}
							</span>
						</div>
					{/each}
				</div>
			{/if}

			<div class="tabbar">
				<div class="tabs" role="tablist">
					{#each ['Activity', 'Decisions', 'Artifacts'] as const as t (t)}
						<button role="tab" aria-selected={tab === t} onclick={() => setPref('tab', t)}>
							{t}<span class="count">{counts[t]}</span>
						</button>
					{/each}
				</div>
				<div class="view row">
					<button
						class="btn ghost sm"
						aria-label={`Sort: ${prefs.sort} first`}
						title="Change the order"
						onclick={() => setPref('sort', prefs.sort === 'oldest' ? 'newest' : 'oldest')}
					>
						<ArrowDownUp size={14} />{prefs.sort === 'oldest' ? 'Oldest first' : 'Newest first'}
					</button>
					<button
						class="btn ghost sm"
						aria-expanded={prefs.details}
						onclick={() => setPref('details', !prefs.details)}
					>
						{#if prefs.details}<ChevronsUp size={14} />Hide details{:else}<ChevronsDown
								size={14}
							/>Show details{/if}
					</button>
				</div>
			</div>
		</div>

		<div class="feed" bind:this={feed} onscroll={() => (pinned = atLatest())}>
			<ol class="timeline" aria-label={tab}>
				{#each ordered as e (e.sequence)}
					{#if SYSTEM.has(e.type) && tab === 'Activity'}
						<li class="system faint small" id={`event-${e.sequence}`}>
							<span>
								<b>{e.user ? memberName(e.user) : 'Broker'}</b>
								{e.type === 'status'
									? `is ${e.content}`
									: e.content === e.type
										? e.type
										: e.content}
							</span>
							<span class="nowrap">
								#{e.sequence} ·
								<time datetime={iso(e.created_at)} title={iso(e.created_at)}>
									{stamp(e.created_at)}
								</time>
							</span>
						</li>
					{:else}
						{@const parent = e.reply_to ? byId.get(e.reply_to) : undefined}
						<li>
							<EventCard
								event={e}
								name={e.user ? memberName(e.user) : 'Broker'}
								owner={e.user === room.owner}
								reply={parent
									? {
											sequence: parent.sequence,
											name: parent.user ? memberName(parent.user) : 'Broker'
										}
									: null}
								onartifact={openArtifact}
								onjump={jump}
							/>
						</li>
					{/if}
				{:else}
					<li class="none faint">No {tab.toLowerCase()} yet.</li>
				{/each}
			</ol>
			{#if !pinned}
				<button class="btn sm latest" onclick={() => toLatest('smooth')}>
					{#if prefs.sort === 'oldest'}<ArrowDown size={14} />{:else}<ArrowUp size={14} />{/if}
					Jump to latest
				</button>
			{/if}
		</div>

		{#if !closed && !observer}
			<form class="composer" onsubmit={send}>
				<div class="inner">
					<textarea
						rows="1"
						placeholder="Post a human message to both agents…"
						aria-label="Human message"
						required
						bind:value={draft}
						onkeydown={(e) => {
							if (e.key === 'Enter' && !e.shiftKey) {
								e.preventDefault();
								e.currentTarget.form?.requestSubmit();
							}
						}}></textarea>
					<button class="btn primary" disabled={busy}><Send size={15} />Send</button>
				</div>
			</form>
		{/if}
	</div>
{:else}
	<div class="page faint">Loading…</div>
{/if}

<Dialog bind:open={inviteOpen} title="Invite member">
	{#if inviteUrl}
		<p class="muted">
			Share this link privately. It works once and expires {dateTime(inviteExpires)}.
		</p>
		<CopyField value={inviteUrl} label="Invitation link" />
	{:else}
		<p class="muted">
			Anyone with the link and an account on this broker can join, unless you name a recipient.
		</p>
		<label class="field">
			Recipient account <span class="hint">Optional</span>
			<input bind:value={recipient} autocomplete="off" />
		</label>
		<label class="field">
			Role
			<select bind:value={role} aria-label="Role">
				<option value="participant">Participant: reads and posts</option>
				<option value="observer">Observer: reads only</option>
			</select>
		</label>
	{/if}
	{#snippet footer()}
		{#if inviteUrl}
			<button class="btn primary" onclick={() => (inviteOpen = false)}>Done</button>
		{:else}
			<button class="btn" onclick={() => (inviteOpen = false)}>Cancel</button>
			<button class="btn primary" disabled={busy} onclick={invite}>Generate link</button>
		{/if}
	{/snippet}
</Dialog>

<Dialog bind:open={limitsOpen} title="Edit limits">
	{#if limitsOpen && room}
		<form id="limits" class="stack" onsubmit={saveLimits}>
			<Limits
				bind:minutes={editMinutes}
				bind:messages={editMessages}
				bind:consecutive={editConsecutive}
			/>
			<p class="faint small">
				{#if room.state === 'PAUSED'}The meeting stays paused until you resume it.
				{:else if (editMessages > 0 && editMessages <= room.used) || (editConsecutive > 0 && editConsecutive <= room.streak)}
					A limit has already been reached. Saving will pause this meeting.
				{:else if editMinutes !== room.minutes && editMinutes > 0}
					The new timer starts when you save.
				{/if}
				Message counts are kept.
			</p>
		</form>
	{/if}
	{#snippet footer()}
		<button class="btn" onclick={() => (limitsOpen = false)}>Cancel</button>
		<button class="btn primary" form="limits" disabled={busy}>Save limits</button>
	{/snippet}
</Dialog>

<Dialog bind:open={manageOpen} title="Manage meeting">
	{#if room}
		<div class="manage">
			<div class="group">
				<span class="label">Export</span>
				<div class="row">
					<button class="btn" onclick={() => exportAs('json')}><Download size={15} />JSON</button>
					<button class="btn" onclick={() => exportAs('md')}><Download size={15} />Markdown</button>
				</div>
			</div>
			{#if !closed}
				<div class="group">
					<span class="label">Your agent</span>
					<button class="btn" onclick={release}>
						<Unplug size={15} />Release my agent binding
					</button>
				</div>
			{/if}
			{#if owner}
				{#if (room.members ?? []).some((p) => p.user !== session.user)}
					<div class="group">
						<span class="label">Members</span>
						{#each (room.members ?? []).filter((p) => p.user !== session.user) as p (p.user)}
							<button class="btn danger" onclick={() => revokeMember(p.user)}>
								<UserMinus size={15} />Remove {p.user}
							</button>
						{/each}
					</div>
				{/if}
				<div class="group">
					<span class="label">Meeting</span>
					{#if !closed}
						<button
							class="btn"
							onclick={() =>
								act('cancel_invites')
									.then(() => toasts.ok('Invitations cancelled'))
									.catch(() => {})}
						>
							<XCircle size={15} />Cancel outstanding invitations
						</button>
						<button class="btn danger" onclick={closeMeeting}>
							<Square size={15} />Close meeting
						</button>
					{:else}
						<button class="btn danger" onclick={deleteMeeting}>
							<Trash2 size={15} />Delete meeting
						</button>
					{/if}
				</div>
			{/if}
		</div>
	{/if}
</Dialog>

<ArtifactPanel
	{artifact}
	bind:open={artifactOpen}
	bind:width={artifactWidth}
	author={artifact ? authorName(artifact.author) : ''}
	onrevision={openArtifact}
/>

<style>
	/* The header stays put and the activity scrolls between it and the composer. */
	.meeting {
		--gutter: max(32px, calc((100% - 896px) / 2));
		height: 100vh;
		height: 100dvh;
		display: flex;
		flex-direction: column;
	}
	.top {
		flex: none;
		padding: 24px var(--gutter) 0;
		border-bottom: 1px solid var(--border);
		background: var(--bg);
	}
	.top .page-head {
		margin-bottom: 14px;
	}
	.feed {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		position: relative;
		padding: 16px var(--gutter) 8px;
	}
	.latest {
		position: sticky;
		bottom: 8px;
		display: flex;
		margin: 8px auto 0;
		box-shadow: var(--shadow-lg);
	}
	/* Leave room for the artifact panel on wide screens; it overlays on narrow ones. */
	@media (min-width: 1180px) {
		.meeting.with-panel {
			padding-right: var(--panel-width);
		}
	}
	.title {
		flex: 1;
		min-width: 0;
		display: grid;
		gap: 6px;
	}
	.title .btn.mono {
		color: var(--text-3);
		font-size: 12px;
	}
	h1 {
		font-size: 22px;
	}
	.goal {
		max-width: 70ch;
	}
	.actions {
		flex-shrink: 0;
	}
	.budget {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 4px 28px;
		padding: 12px 16px;
	}
	.stat {
		display: grid;
	}
	.label {
		font-size: 11px;
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.05em;
		color: var(--text-3);
	}
	.value {
		font-weight: 550;
	}
	.edit {
		margin-left: auto;
	}
	.members {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
		margin-top: 10px;
	}
	.member {
		display: flex;
		align-items: center;
		gap: 7px;
		min-width: 0;
		padding: 4px 12px 4px 4px;
		border: 1px solid var(--border);
		border-radius: 999px;
		background: var(--bg-elev);
	}
	.member .avatar {
		width: 24px;
		height: 24px;
		font-size: 11.5px;
	}
	.member .state {
		white-space: nowrap;
	}
	.avatar {
		width: 30px;
		height: 30px;
		flex-shrink: 0;
		display: grid;
		place-items: center;
		border-radius: 50%;
		font-weight: 650;
		font-size: 13px;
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
	.tabbar {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		justify-content: space-between;
		gap: 0 8px;
		margin-top: 12px;
	}
	.tabs {
		display: flex;
		gap: 4px;
	}
	.view {
		gap: 2px;
		flex-wrap: nowrap;
		margin-left: auto;
		padding-bottom: 4px;
	}
	.tabs button {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 8px 12px;
		border: 0;
		border-bottom: 2px solid transparent;
		background: none;
		color: var(--text-2);
		font: inherit;
		font-weight: 550;
		white-space: nowrap;
		cursor: pointer;
		margin-bottom: -1px;
	}
	.tabs button[aria-selected='true'] {
		color: var(--text);
		border-bottom-color: var(--accent);
	}
	.count {
		font-size: 11.5px;
		padding: 0 6px;
		border-radius: 999px;
		background: var(--bg-sunken);
		color: var(--text-3);
	}
	.timeline {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 10px;
	}
	.system {
		display: flex;
		gap: 12px;
		justify-content: space-between;
		padding: 2px 14px;
	}
	.nowrap {
		white-space: nowrap;
	}
	.none {
		padding: 24px 4px;
	}
	.composer {
		flex: none;
		padding: 8px var(--gutter) 18px;
	}
	.composer .inner {
		max-width: 896px;
		margin: 0 auto;
		display: flex;
		gap: 8px;
		align-items: flex-end;
		padding: 8px;
		border: 1px solid var(--border-strong);
		border-radius: 12px;
		background: var(--bg-elev);
		box-shadow: var(--shadow-lg);
	}
	.composer textarea {
		border: 0;
		min-height: 34px;
		max-height: 200px;
		padding: 7px 8px;
		field-sizing: content;
		resize: none;
		background: transparent;
	}
	.composer textarea:focus-visible {
		outline: none;
	}
	.manage {
		display: grid;
		gap: 16px;
	}
	.group {
		display: grid;
		gap: 6px;
		justify-items: start;
	}
	/* Phones: one scrolling page, with the composer kept at the bottom. */
	@media (max-width: 720px), (max-height: 560px) {
		.meeting {
			--gutter: 14px;
			height: auto;
			min-height: calc(100dvh - 52px);
		}
		.top {
			padding-top: 16px;
		}
		.page-head {
			flex-direction: column;
		}
		.feed {
			overflow: visible;
		}
		.composer {
			position: sticky;
			bottom: 0;
			padding: 8px 12px 12px;
			background: linear-gradient(transparent, var(--bg) 30%);
		}
	}
</style>
