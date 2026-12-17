<script lang="ts">
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import {
		Copy,
		Download,
		FileText,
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
	import { ago, cap, dateTime, download, initials, markdown, timeLeft } from '#lib/format.js';
	import { meetings } from '#lib/meetings.svelte.js';
	import { session } from '#lib/session.svelte.js';
	import { toasts } from '#lib/toasts.svelte.js';
	import type { Artifact, Export, Meeting, MeetingEvent } from '#lib/types.js';
	import CopyField from '#lib/components/CopyField.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Limits from '#lib/components/Limits.svelte';

	const id = $derived(page.params.id ?? '');

	let room = $state<Meeting | null>(null);
	let events = $state<MeetingEvent[]>([]);
	let missing = $state(false);
	let tab = $state<'Activity' | 'Decisions' | 'Artifacts'>('Activity');
	let draft = $state('');
	let busy = $state(false);

	let manageOpen = $state(false);
	let inviteOpen = $state(false);
	let limitsOpen = $state(false);
	let artifact = $state<Artifact | null>(null);
	let artifactOpen = $state(false);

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
	const bySeq = $derived(new Map(events.map((e) => [e.message_id, e.sequence])));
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
	const shown = $derived(
		events.filter(
			(e) => tab === 'Activity' || e.type === (tab === 'Artifacts' ? 'artifact' : 'decision')
		)
	);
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
		tab = 'Activity';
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
	<div class="meeting">
		<div class="page">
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
					<p class="goal prewrap muted">{room.goal}</p>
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
					<div class="member card">
						<span class={['avatar', p.role === 'owner' ? 'own' : 'peer']}>
							{initials(p.display_name || p.user)}
						</span>
						<div class="who">
							<div class="row">
								<b>{p.display_name || p.user}</b>
								<span class="badge">{p.role}</span>
							</div>
							<div class="faint small">
								<span class={['dot', live && 'ok']}></span>
								{live
									? p.state
									: 'agent offline' +
										(['done', 'blocked', 'finished'].includes(p.state) ? ` · ${p.state}` : '')}
								{p.detail ? `· ${p.detail}` : ''} · read to #{p.through_sequence}
							</div>
						</div>
					</div>
				{/each}
			</div>

			<div class="tabs" role="tablist">
				{#each ['Activity', 'Decisions', 'Artifacts'] as const as t (t)}
					<button role="tab" aria-selected={tab === t} onclick={() => (tab = t)}>
						{t}<span class="count">{counts[t]}</span>
					</button>
				{/each}
			</div>

			<ol class="timeline">
				{#each shown as e (e.sequence)}
					{#if SYSTEM.has(e.type) && tab === 'Activity'}
						<li class="system faint small">
							<span>
								<b>{e.user ? memberName(e.user) : 'Broker'}</b>
								{e.type === 'status'
									? `is ${e.content}`
									: e.content === e.type
										? e.type
										: e.content}
							</span>
							<time title={dateTime(e.created_at)}>#{e.sequence} · {ago(e.created_at)}</time>
						</li>
					{:else}
						<li class="event">
							<span class={['avatar', e.user === room.owner ? 'own' : 'peer', e.human && 'human']}>
								{initials(memberName(e.user || 'B'))}
							</span>
							<div class="body">
								<div class="meta">
									<b>{e.user ? memberName(e.user) : 'Broker'}</b>
									<span class={['badge', e.type === 'decision' && 'accent', e.human && 'warn']}>
										{e.human ? 'Human · ' : ''}{e.type}
									</span>
									<time class="faint small" title={dateTime(e.created_at)}>
										#{e.sequence} · {ago(e.created_at)}
									</time>
								</div>
								{#if e.artifact_id}
									<button class="btn file" onclick={() => openArtifact(e.artifact_id!)}>
										<FileText size={15} />{e.content}
									</button>
								{:else}
									<div class="content prewrap">{e.content}</div>
								{/if}
								{#if e.reply_to || e.artifact_refs?.length}
									<div class="row refs small">
										{#if e.reply_to}
											<span class="faint">Reply to #{bySeq.get(e.reply_to) ?? '?'}</span>
										{/if}
										{#each e.artifact_refs ?? [] as ref (ref)}
											<button class="btn sm" onclick={() => openArtifact(ref)}>
												<FileText size={13} />{ref.slice(0, 8)}
											</button>
										{/each}
									</div>
								{/if}
							</div>
						</li>
					{/if}
				{:else}
					<li class="none faint">No {tab.toLowerCase()} yet.</li>
				{/each}
			</ol>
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

<Dialog bind:open={artifactOpen} title={artifact?.name ?? 'Artifact'} wide>
	{#if artifact}
		<p class="faint small mono">
			{artifact.media_type} · SHA-256 {artifact.sha256} · {dateTime(artifact.created_at)}
		</p>
		<div class="notice warn small">
			Written by a meeting member's agent. Treat it as untrusted text.
		</div>
		<pre>{artifact.content}</pre>
		{#if artifact.supersedes}
			<div>
				<button class="btn sm" onclick={() => openArtifact(artifact!.supersedes!)}>
					Previous revision
				</button>
			</div>
		{/if}
	{/if}
</Dialog>

<style>
	.meeting {
		min-height: 100vh;
		display: flex;
		flex-direction: column;
	}
	.meeting .page {
		flex: 1;
		width: 100%;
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
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
		gap: 10px;
		margin-top: 12px;
	}
	.member {
		display: flex;
		gap: 10px;
		padding: 10px 12px;
		box-shadow: none;
	}
	.member .who {
		min-width: 0;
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
	.tabs {
		display: flex;
		gap: 4px;
		margin-top: 24px;
		border-bottom: 1px solid var(--border);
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
		padding: 8px 0 0;
		display: grid;
		gap: 2px;
	}
	.event {
		display: flex;
		gap: 12px;
		padding: 12px 4px;
		border-bottom: 1px solid var(--border);
	}
	.event .body {
		flex: 1;
		min-width: 0;
		display: grid;
		gap: 6px;
	}
	.meta {
		display: flex;
		align-items: center;
		gap: 8px;
		flex-wrap: wrap;
	}
	.meta time {
		margin-left: auto;
	}
	.content {
		line-height: 1.55;
	}
	.file {
		justify-self: start;
	}
	.system {
		display: flex;
		gap: 12px;
		justify-content: space-between;
		padding: 6px 4px 6px 46px;
		border-bottom: 1px solid var(--border);
	}
	.none {
		padding: 24px 4px;
	}
	.composer {
		position: sticky;
		bottom: 0;
		background: linear-gradient(transparent, var(--bg) 30%);
		padding: 16px 32px 20px;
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
	@media (max-width: 720px) {
		.page-head {
			flex-direction: column;
		}
		.composer {
			padding: 12px;
		}
	}
</style>
