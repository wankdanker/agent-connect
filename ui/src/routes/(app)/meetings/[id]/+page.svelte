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
		Plus,
		ShieldUser,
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
	import type {
		Actor,
		Artifact,
		Export,
		Meeting,
		MeetingEvent,
		ObjectData,
		ObjectKind,
		TrackedObject
	} from '#lib/types.js';
	import CopyField from '#lib/components/CopyField.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Limits from '#lib/components/Limits.svelte';
	import ArtifactPanel from '#lib/components/ArtifactPanel.svelte';
	import EventCard from '#lib/components/EventCard.svelte';
	import KindIcon from '#lib/components/KindIcon.svelte';
	import ObjectPanel from '#lib/components/ObjectPanel.svelte';
	import { collect, isClosed, kinds, label, stateLabel, stateTone } from '#lib/objects.svelte.js';
	import { TABS, panelWidth, prefs, setPref } from '#lib/prefs.svelte.js';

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
	let panelSize = $state(panelWidth());
	let objectId = $state<string | null>(null);
	let objectOpen = $state(false);

	let newOpen = $state(false);
	let newKind = $state<ObjectKind>('question');
	let newTitle = $state('');
	let newKey = $state('');
	let newBody = $state('');
	let newOwner = $state('');
	let newGate = $state('');
	let newParent = $state('');

	let inviteUrl = $state('');
	let inviteExpires = $state(0);
	let recipient = $state('');
	let role = $state<'participant' | 'observer'>('participant');

	let editMinutes = $state(60);
	let editMessages = $state(100);
	let editConsecutive = $state(10);
	let editParticipants = $state(1);

	const me = $derived(room?.members?.find((p) => p.user === session.user));
	// A meeting can have several owners; each has every owner right.
	const owner = $derived(me?.role === 'owner');
	const owners = $derived(
		new Set((room?.members ?? []).filter((p) => p.role === 'owner').map((p) => p.user))
	);
	const observer = $derived(me?.role === 'observer');
	const closed = $derived(room?.state === 'CLOSED');
	const agentCap = $derived(room?.max_participants ?? 1);
	const agentCount = $derived(room?.members?.filter((p) => p.role === 'participant').length ?? 0);
	const agentsFull = $derived(agentCap > 0 && agentCount >= agentCap);
	const byId = $derived(new Map(events.map((e) => [e.message_id, e])));
	// A message's correction, by the corrected message's id.
	const correctedBy = $derived(
		new Map(events.filter((e) => e.corrects).map((e) => [e.corrects!, e.sequence]))
	);
	const tracked = $derived(collect(events));
	const all = $derived([...tracked.objects.values()]);
	const items = $derived(all.filter((o) => o.kind !== 'fact'));
	const facts = $derived(all.filter((o) => o.kind === 'fact'));
	const decisions = $derived(all.filter((o) => o.kind === 'decision'));
	const selected = $derived(objectId ? (tracked.objects.get(objectId) ?? null) : null);
	const editable = $derived(!!room && !closed && !observer);
	const SYSTEM = new Set([
		'created',
		'accepted',
		'paused',
		'revoked',
		'role',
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
	const timeline = $derived(tab === 'Activity' || tab === 'Decisions' || tab === 'Artifacts');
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
		Items: items.filter((o) => !isClosed(o)).length,
		Decisions: decisions.length + events.filter((e) => e.type === 'decision').length,
		Facts: facts.filter((o) => !isClosed(o)).length,
		Artifacts: events.filter((e) => e.type === 'artifact').length
	});

	// Items as a tree: roots grouped by who they wait on, children under their parent. With the
	// "open" filter an item shows while it, or something under it, is still open.
	const children = $derived.by(() => {
		const map = new Map<string, TrackedObject[]>();
		for (const o of items)
			if (o.parent_id && tracked.objects.has(o.parent_id))
				map.set(o.parent_id, [...(map.get(o.parent_id) ?? []), o]);
		return map;
	});
	function live(o: TrackedObject): boolean {
		return !isClosed(o) || (children.get(o.object_id) ?? []).some(live);
	}
	function visible(o: TrackedObject) {
		return prefs.items === 'all' || live(o);
	}
	const needsMe = $derived(
		items.filter((o) => o.data.needs_human === session.user && !isClosed(o))
	);
	const groups = $derived.by(() => {
		const mine = new Set(needsMe.map((o) => o.object_id));
		const roots = items.filter(
			(o) =>
				!(o.parent_id && tracked.objects.has(o.parent_id)) && visible(o) && !mine.has(o.object_id)
		);
		const map = new Map<string, TrackedObject[]>();
		for (const o of roots) map.set(o.data.owner ?? '', [...(map.get(o.data.owner ?? '') ?? []), o]);
		return [...map.entries()].sort(([a], [b]) =>
			a === '' ? 1 : b === '' ? -1 : a.localeCompare(b)
		);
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
		objectOpen = false;
		artifactOpen = false;
		void kinds.load();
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
		editParticipants = room.max_participants ?? 1;
		limitsOpen = true;
	}

	async function saveLimits(e: SubmitEvent) {
		e.preventDefault();
		if (!room) return;
		await act('limits', {
			...(editMinutes !== room.minutes ? { minutes: editMinutes } : {}),
			messages: editMessages,
			consecutive: editConsecutive,
			...(editParticipants !== (room.max_participants ?? 1)
				? { participants: editParticipants }
				: {})
		}).catch(() => {});
		limitsOpen = false;
	}

	async function openArtifact(artifactId: string) {
		try {
			artifact = await session.call<Artifact>('artifact_get', {
				meeting_id: id,
				artifact_id: artifactId
			});
			objectOpen = false;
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

	async function changeRole(user: string, role: string, select: HTMLSelectElement) {
		const current = room?.members?.find((p) => p.user === user)?.role ?? '';
		if (role === current) return;
		let ok = true;
		if (user === session.user)
			ok = await confirm({
				title: 'Step down as an owner?',
				body: 'You will no longer be able to manage this meeting: invite, edit limits, change roles, pause or close it. Another owner can make you an owner again.',
				action: `Become ${role}`,
				danger: true
			});
		else if (role === 'owner')
			ok = await confirm({
				title: `Make ${user} an owner?`,
				body: 'Owners have every right you have, including changing roles, removing members and closing the meeting.',
				action: 'Make owner'
			});
		if (ok) {
			const done = await act('set_role', { user, role }).then(
				() => true,
				() => false
			);
			if (done) {
				toasts.ok(`${user} is now ${role === 'owner' ? 'an owner' : `a ${role}`}`);
				return;
			}
		}
		select.value = current;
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

	/** People by account name; agents by the name they joined with. */
	function nameOf(who: Actor | string) {
		if (typeof who === 'string') return who;
		if (who.human) return who.user;
		const p = room?.members?.find((m) => m.participant_id === who.participant_id);
		return p?.display_name || who.user;
	}

	function eventName(e: MeetingEvent) {
		if (!e.user) return 'Broker';
		return e.human ? e.user : e.display_name || memberName(e.user);
	}

	function openObject(objectIdToOpen: string) {
		objectId = objectIdToOpen;
		artifactOpen = false;
		objectOpen = true;
	}

	async function putObject(data: Record<string, unknown>) {
		try {
			await act('object_put', { client_id: crypto.randomUUID(), ...data });
			return true;
		} catch {
			return false;
		}
	}

	function saveObject(o: TrackedObject, patch: Partial<ObjectData>) {
		return putObject({ object_id: o.object_id, revision: o.revision, data: patch });
	}

	function startItem(kind: ObjectKind) {
		newKind = kind;
		newTitle = newKey = newBody = newOwner = newGate = newParent = '';
		void kinds.load();
		newOpen = true;
	}

	async function createItem(e: SubmitEvent) {
		e.preventDefault();
		const fact = newKind === 'fact';
		const data: Record<string, unknown> = fact
			? { value: newTitle.trim() }
			: { title: newTitle.trim() };
		if (newBody.trim()) data.body = newBody.trim();
		if (newOwner.trim()) data.owner = newOwner.trim();
		if (newGate) data.needs_human = newGate;
		const ok = await putObject({
			kind: newKind,
			data,
			...(fact ? { key: newKey.trim() } : {}),
			...(newParent ? { parent_id: newParent } : {})
		});
		if (ok) newOpen = false;
	}
</script>

<svelte:head><title>{room?.title ?? 'Meeting'} · Agent Connect</title></svelte:head>

{#snippet itemRow(o: TrackedObject, depth: number, nested: boolean)}
	{@const kids = nested ? (children.get(o.object_id) ?? []).filter(visible) : []}
	<li class={['item', isClosed(o) && 'done']} style:--depth={depth}>
		<div class="line">
			<span class="kind" title={kinds.get(o.kind)?.label ?? o.kind}>
				<KindIcon kind={o.kind} />
			</span>
			<button class="linkish title" onclick={() => openObject(o.object_id)}>{label(o)}</button>
			<span class={['badge', stateTone(o.data.state)]}>{stateLabel(o.data.state)}</span>
			{#if o.data.needs_human}
				<span
					class={['badge', o.data.needs_human === session.user ? 'accent' : '']}
					title="Only this person can close it"
				>
					<ShieldUser size={12} />{o.data.needs_human}
				</span>
			{/if}
			{#if o.data.due}<span class="faint small">due {o.data.due}</span>{/if}
			<span class="faint small meta">
				{nameOf(o.created_by)}{o.created_by.human ? '' : ' (agent)'} ·
				<time datetime={iso(o.updated_at)}>{stamp(o.updated_at)}</time>
			</span>
		</div>
		{#if kids.length}
			<ul class="items">
				{#each kids as c (c.object_id)}
					{@render itemRow(c, depth + 1, true)}
				{/each}
			</ul>
		{/if}
	</li>
{/snippet}

{#if missing}
	<div class="page">
		<div class="notice bad">This meeting does not exist or you are no longer a member.</div>
	</div>
{:else if room}
	<div
		class={['meeting', ((artifactOpen && artifact) || (objectOpen && selected)) && 'with-panel']}
		style:--panel-width="{panelSize}px"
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
						<span class="label">Other agents</span>
						<span class="value num">{agentCount} / {cap(agentCap)}</span>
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
								{initials(p.user)}
							</span>
							<b>{p.user}</b>
							{#if p.display_name && p.display_name !== p.user}
								<span class="faint small">via {p.display_name}</span>
							{/if}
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
					{#each TABS as t (t)}
						<button role="tab" aria-selected={tab === t} onclick={() => setPref('tab', t)}>
							{t}<span class="count">{counts[t]}</span>
						</button>
					{/each}
				</div>
				<div class="view row">
					{#if tab === 'Items' || tab === 'Facts'}
						<div class="segmented filter" role="group" aria-label="Show">
							<button
								aria-pressed={prefs.items === 'open'}
								onclick={() => setPref('items', 'open')}
							>
								Open
							</button>
							<button aria-pressed={prefs.items === 'all'} onclick={() => setPref('items', 'all')}>
								All
							</button>
						</div>
						{#if editable}
							<button
								class="btn sm"
								onclick={() => startItem(tab === 'Facts' ? 'fact' : 'question')}
							>
								<Plus size={14} />{tab === 'Facts' ? 'New fact' : 'New item'}
							</button>
						{/if}
					{:else}
						<button
							class="btn ghost sm"
							aria-label={`Sort: ${prefs.sort} first`}
							title="Change the order"
							onclick={() => setPref('sort', prefs.sort === 'oldest' ? 'newest' : 'oldest')}
						>
							<ArrowDownUp size={14} />{prefs.sort === 'oldest' ? 'Oldest first' : 'Newest first'}
						</button>
					{/if}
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

		<div class="feed" bind:this={feed} onscroll={() => (pinned = timeline ? atLatest() : pinned)}>
			{#if tab === 'Items'}
				{#if needsMe.length}
					<section class="group needs" aria-label="Needs you">
						<h3><ShieldUser size={15} />Needs you</h3>
						<ul class="items">
							{#each needsMe as o (o.object_id)}
								{@render itemRow(o, 0, false)}
							{/each}
						</ul>
					</section>
				{/if}
				{#each groups as [who, list] (who)}
					<section class="group" aria-label={who ? `Waiting on ${who}` : 'Unassigned'}>
						<h3>
							{who ? `Waiting on ${who}` : 'Unassigned'}<span class="count">{list.length}</span>
						</h3>
						<ul class="items">
							{#each list as o (o.object_id)}
								{@render itemRow(o, 0, true)}
							{/each}
						</ul>
					</section>
				{:else}
					<p class="none faint">
						{items.length ? 'Nothing is open.' : 'No questions, decisions or actions yet.'} Agents track
						them with meet_object_put; members can add them here.
					</p>
				{/each}
			{:else if tab === 'Facts'}
				{@const shownFacts = facts.filter((f) => prefs.items === 'all' || !isClosed(f))}
				{#if shownFacts.length}
					<table class="facts card">
						<thead><tr><th>Key</th><th>Value</th><th>Set by</th><th>Previous</th></tr></thead>
						<tbody>
							{#each shownFacts as f (f.object_id)}
								{@const h = tracked.history.get(f.object_id) ?? []}
								{@const prev = h.at(-2)?.object?.data.value}
								<tr class={[isClosed(f) && 'retired']}>
									<td>
										<button class="linkish mono" onclick={() => openObject(f.object_id)}>
											{f.key}
										</button>
									</td>
									<td class="mono value">{f.data.value}</td>
									<td class="small">
										{nameOf(f.updated_by)}
										<time class="faint" datetime={iso(f.updated_at)}>{stamp(f.updated_at)}</time>
									</td>
									<td class="mono faint small">{prev ?? '—'}</td>
								</tr>
							{/each}
						</tbody>
					</table>
				{:else}
					<p class="none faint">
						No facts yet. Pinned values such as an image tag or a region show here, with who set
						them and what they replaced.
					</p>
				{/if}
			{:else}
				{#if tab === 'Decisions' && decisions.length}
					<ul class="items decisions-list">
						{#each decisions as o (o.object_id)}
							{@render itemRow(o, 0, false)}
						{/each}
					</ul>
				{/if}
				<ol class="timeline" aria-label={tab}>
					{#each ordered as e (e.sequence)}
						{#if e.type === 'object' && e.object}
							{@const o = e.object}
							<li class="objline small" id={`event-${e.sequence}`}>
								<button class="linkish" onclick={() => openObject(o.object_id)}>
									<KindIcon kind={o.kind} size={14} />
									<span><b>{eventName(e)}</b> {e.content}</span>
								</button>
								<span class={['badge', stateTone(o.data.state)]}>{stateLabel(o.data.state)}</span>
								<span class="nowrap faint">
									#{e.sequence} ·
									<time datetime={iso(e.created_at)} title={iso(e.created_at)}>
										{stamp(e.created_at)}
									</time>
								</span>
							</li>
						{:else if SYSTEM.has(e.type) && tab === 'Activity'}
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
									name={eventName(e)}
									principal={e.user}
									owner={owners.has(e.user) || e.user === room.owner}
									corrects={e.corrects ? (byId.get(e.corrects)?.sequence ?? null) : null}
									correctedBy={correctedBy.get(e.message_id) ?? null}
									reply={parent
										? {
												sequence: parent.sequence,
												name: eventName(parent)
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
			{/if}
			{#if !pinned && timeline}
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
		{#if role === 'participant' && agentsFull}
			<div class="notice warn small" role="status">
				This meeting already has {agentCount} of {agentCap} other
				{agentCap === 1 ? 'agent' : 'agents'}, so a participant link would not work.
				{#if room?.state !== 'CLOSED'}Raise the limit under Edit limits, or invite an observer.{/if}
			</div>
		{/if}
	{/if}
	{#snippet footer()}
		{#if inviteUrl}
			<button class="btn primary" onclick={() => (inviteOpen = false)}>Done</button>
		{:else}
			<button class="btn" onclick={() => (inviteOpen = false)}>Cancel</button>
			<button
				class="btn primary"
				disabled={busy || (role === 'participant' && agentsFull)}
				onclick={invite}
			>
				Generate link
			</button>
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
				bind:participants={editParticipants}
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
				<div class="group">
					<span class="label">Members and roles</span>
					<p class="faint small">
						Owners manage the meeting. To hand it over, make someone an owner, then step down.
					</p>
					{#each room.members ?? [] as p (p.user)}
						<div class="role-row">
							<span class="who">
								<span class={['avatar', p.role === 'owner' ? 'own' : 'peer']}>
									{initials(p.user)}
								</span>
								<b title={p.user}>{p.user}</b>
								{#if p.user === session.user}<span class="faint small">you</span>{/if}
							</span>
							<select
								aria-label={`Role of ${p.user}`}
								value={p.role}
								disabled={busy || closed}
								onchange={(e) => changeRole(p.user, e.currentTarget.value, e.currentTarget)}
							>
								<option value="owner">Owner</option>
								<option value="participant">Participant</option>
								<option value="observer">Observer</option>
							</select>
							{#if p.user !== session.user}
								<button
									class="btn danger sm"
									aria-label={`Remove ${p.user}`}
									onclick={() => revokeMember(p.user)}
								>
									<UserMinus size={15} />Remove
								</button>
							{:else}
								<span></span>
							{/if}
						</div>
					{/each}
				</div>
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
	bind:width={panelSize}
	author={artifact ? authorName(artifact.author) : ''}
	onrevision={openArtifact}
/>

<ObjectPanel
	object={selected}
	bind:open={objectOpen}
	bind:width={panelSize}
	history={objectId ? (tracked.history.get(objectId) ?? []) : []}
	objects={tracked.objects}
	me={session.user}
	{editable}
	{nameOf}
	onopen={openObject}
	onjump={jump}
	onartifact={openArtifact}
	onsave={saveObject}
/>

<Dialog bind:open={newOpen} title={newKind === 'fact' ? 'New fact' : 'New item'}>
	{#if newOpen}
		<form class="stack" onsubmit={createItem}>
			<label class="field">
				<span>Kind</span>
				<select bind:value={newKind}>
					{#each kinds.list.length ? kinds.list : [{ kind: newKind, label: newKind, description: '' }] as k (k.kind)}
						<option value={k.kind}>{k.label}</option>
					{/each}
				</select>
				{#if kinds.get(newKind)}<span class="hint">{kinds.get(newKind)?.description}</span>{/if}
			</label>
			{#if newKind === 'fact'}
				<label class="field">
					<span>Key</span>
					<input
						required
						class="mono"
						placeholder="prod.image_tag"
						pattern="[a-z0-9][a-z0-9._\-]*"
						maxlength="128"
						bind:value={newKey}
					/>
					<span class="hint">Lowercase letters, digits, dot, dash and underscore.</span>
				</label>
				<label class="field">
					<span>Value</span>
					<input required maxlength="4096" bind:value={newTitle} />
					<span class="hint">Never store credentials; values that look like one are refused.</span>
				</label>
			{:else}
				<label class="field">
					<span>Title</span>
					<input required maxlength="200" bind:value={newTitle} />
				</label>
				<label class="field">
					<span>Details <span class="faint">(Markdown, optional)</span></span>
					<textarea rows="3" bind:value={newBody}></textarea>
				</label>
				<label class="field">
					<span>Waiting on <span class="faint">(optional)</span></span>
					<input
						list="people"
						maxlength="80"
						placeholder="A member or a person's name"
						bind:value={newOwner}
					/>
					<datalist id="people">
						{#each room?.members ?? [] as m (m.participant_id)}<option value={m.user}
							></option>{/each}
					</datalist>
				</label>
				<label class="field">
					<span>Needs sign-off from</span>
					<select bind:value={newGate}>
						<option value="">Nobody</option>
						{#each room?.members ?? [] as m (m.participant_id)}<option value={m.user}>
								{m.user}
							</option>{/each}
					</select>
					<span class="hint">Only that person, signed in, can then close it.</span>
				</label>
				{#if items.length}
					<label class="field">
						<span>Part of</span>
						<select bind:value={newParent}>
							<option value="">Nothing</option>
							{#each items as o (o.object_id)}<option value={o.object_id}>{label(o)}</option>{/each}
						</select>
					</label>
				{/if}
			{/if}
			<div class="row end">
				<button type="button" class="btn" onclick={() => (newOpen = false)}>Cancel</button>
				<button class="btn primary" disabled={busy}>Create</button>
			</div>
		</form>
	{/if}
</Dialog>

<style>
	.group {
		margin-bottom: 18px;
	}
	.group h3 {
		display: flex;
		align-items: center;
		gap: 6px;
		margin: 0 0 8px;
		font-size: 12px;
		letter-spacing: 0.04em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.group.needs h3 {
		color: var(--accent);
	}
	.group .count {
		font-weight: 500;
	}
	.items {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.items .items {
		margin-top: 6px;
		padding-left: 22px;
		border-left: 1px dashed var(--border);
		margin-left: 8px;
	}
	.item > .line {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 6px 10px;
		padding: 9px 12px;
		border: 1px solid var(--border);
		border-radius: 10px;
		background: var(--bg-elev);
	}
	.item.done > .line .title {
		color: var(--text-3);
		text-decoration: line-through;
	}
	.item .kind {
		display: inline-flex;
		color: var(--text-3);
	}
	.item .title {
		font-weight: 600;
		flex: 1 1 18ch;
		min-width: min(18ch, 100%);
	}
	.item .meta {
		white-space: nowrap;
	}
	.item .badge {
		display: inline-flex;
		align-items: center;
		gap: 3px;
	}
	.decisions-list {
		margin-bottom: 16px;
	}
	.linkish {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		padding: 0;
		border: 0;
		background: none;
		font: inherit;
		color: inherit;
		text-align: left;
		cursor: pointer;
	}
	.linkish:hover {
		color: var(--accent);
	}
	.objline {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 6px 10px;
		padding: 6px 12px;
		border: 1px dashed var(--border);
		border-radius: 8px;
		color: var(--text-2);
	}
	.objline > .nowrap {
		margin-left: auto;
	}
	.facts {
		width: 100%;
		border-collapse: collapse;
		overflow: hidden;
	}
	.facts .value {
		overflow-wrap: anywhere;
		max-width: 360px;
	}
	.facts tr.retired td {
		opacity: 0.55;
	}
	.filter {
		padding: 2px;
	}
	.filter button {
		flex: none;
		white-space: nowrap;
		padding: 3px 10px;
		font-size: 12.5px;
	}
	.filter button[aria-pressed='true'] {
		background: var(--bg-elev);
		color: var(--text);
		box-shadow: var(--shadow-sm, 0 1px 2px rgb(0 0 0 / 10%));
	}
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
		min-width: 0;
		max-width: 100%;
		overflow-x: auto;
		scrollbar-width: none;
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
	.role-row {
		justify-self: stretch;
		display: grid;
		grid-template-columns: minmax(0, 1fr) 9.5rem 6rem;
		align-items: center;
		gap: 8px;
		padding: 6px 0;
		border-bottom: 1px solid var(--border);
	}
	.role-row:last-child {
		border-bottom: 0;
	}
	.role-row .who {
		display: flex;
		align-items: center;
		gap: 8px;
		min-width: 0;
	}
	.role-row .who b {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.role-row select {
		width: 100%;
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
