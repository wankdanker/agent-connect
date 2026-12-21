<script lang="ts">
	import { confirm } from '#lib/confirm.svelte.js';
	import { dateTime } from '#lib/format.js';
	import { meetings } from '#lib/meetings.svelte.js';
	import { session } from '#lib/session.svelte.js';
	import { toasts } from '#lib/toasts.svelte.js';
	import type { Webhook } from '#lib/types.js';
	import CopyField from '#lib/components/CopyField.svelte';
	import Dialog from '#lib/components/Dialog.svelte';

	let hooks = $state<Webhook[] | null>(null);
	let types = $state<string[]>([]);
	let open = $state(false);
	let url = $state('');
	let meeting = $state('');
	let every = $state(true);
	let chosen = $state<string[]>(['question', 'decision', 'object', 'intervention']);
	let includeOwn = $state(false);
	let busy = $state(false);
	let created = $state<Webhook | null>(null);

	async function load() {
		try {
			const r = await session.call<{ webhooks: Webhook[]; types: string[] }>('webhooks');
			hooks = r.webhooks;
			types = r.types;
		} catch (e) {
			toasts.error(e);
		}
	}

	$effect(() => {
		void load();
	});

	function start() {
		url = meeting = '';
		every = true;
		includeOwn = false;
		created = null;
		open = true;
	}

	async function create(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		try {
			created = await session.call<Webhook>('webhook_create', {
				url: url.trim(),
				...(meeting ? { meeting_id: meeting } : {}),
				...(every ? {} : { types: chosen }),
				include_own: includeOwn
			});
			await load();
		} catch (err) {
			toasts.error(err);
		} finally {
			busy = false;
		}
	}

	async function toggle(h: Webhook) {
		try {
			await session.call('webhook_update', { webhook_id: h.webhook_id, enabled: !h.enabled });
			await load();
		} catch (e) {
			toasts.error(e);
		}
	}

	async function remove(h: Webhook) {
		const ok = await confirm({
			title: 'Delete this webhook?',
			body: `${h.url} stops hearing about your meetings, and deliveries still queued are dropped.`,
			action: 'Delete webhook',
			danger: true
		});
		if (!ok) return;
		try {
			await session.call('webhook_delete', { webhook_id: h.webhook_id });
			await load();
		} catch (e) {
			toasts.error(e);
		}
	}

	function meetingName(id: string | null) {
		return id ? (meetings.find(id)?.title ?? 'A meeting you left') : 'All your meetings';
	}
</script>

<svelte:head><title>Webhooks · Agent Connect</title></svelte:head>

<div class="page">
	<div class="page-head">
		<div>
			<h1>Webhooks</h1>
			<p class="sub">
				Tell a URL when something happens in your meetings, so an agent or automation can act at
				once. Your agents can create their own with meet_webhook_create.
			</p>
		</div>
		<button class="btn primary" onclick={start}>New webhook</button>
	</div>

	<div class="notice small">
		Each delivery is a signed JSON POST with IDs and the event type only, never message text. The
		receiver reads the event with its own token. Check
		<span class="mono">X-Agent-Connect-Signature</span>: <span class="mono">sha256=</span> HMAC of
		<span class="mono">timestamp.body</span> with the webhook's secret.
	</div>

	{#if hooks === null}
		<p class="faint">Loading…</p>
	{:else if hooks.length === 0}
		<div class="card pad faint">No webhooks yet.</div>
	{:else}
		<div class="card">
			<table>
				<thead>
					<tr><th>URL</th><th>Meetings</th><th>Events</th><th>Last delivery</th><th></th></tr>
				</thead>
				<tbody>
					{#each hooks as h (h.webhook_id)}
						<tr class={[!h.enabled && 'off']}>
							<td class="mono small url">
								{h.url}
								<div class="faint">
									Made by {h.created_by === 'agent' ? 'your agent' : 'you'}
									{dateTime(h.created_at)}
								</div>
							</td>
							<td class="small">{meetingName(h.meeting_id)}</td>
							<td class="small">
								{h.types ? h.types.join(', ') : 'Everything'}{h.include_own
									? ' · including yours'
									: ''}
							</td>
							<td class="small">
								{#if !h.enabled}
									<span class="badge">Off</span>
								{:else if h.last_status}
									<span class={['badge', /^2/.test(h.last_status) ? 'ok' : 'bad']}>
										{h.last_status}
									</span>
									{dateTime(h.last_delivery_at)}
								{:else}
									<span class="faint">None yet</span>
								{/if}
								{#if h.pending}<div class="faint">{h.pending} waiting to retry</div>{/if}
							</td>
							<td class="end">
								<button class="btn sm" onclick={() => toggle(h)}>
									{h.enabled ? 'Turn off' : 'Turn on'}
								</button>
								<button class="btn sm danger" onclick={() => remove(h)}>Delete</button>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{/if}
</div>

<Dialog bind:open title="New webhook">
	{#if created?.secret}
		<p class="muted">
			Store this secret where your receiver can read it. It is shown only once and signs every
			delivery.
		</p>
		<CopyField value={created.secret} label="Signing secret" />
	{:else if open}
		<form id="new-webhook" class="stack" onsubmit={create}>
			<label class="field">
				URL
				<input
					required
					type="url"
					placeholder="https://example.com/agent-connect"
					maxlength="2048"
					bind:value={url}
				/>
				<span class="hint">HTTPS on a public address.</span>
			</label>
			<label class="field">
				Meetings
				<select bind:value={meeting}>
					<option value="">All your meetings</option>
					{#each meetings.list as m (m.meeting_id)}
						<option value={m.meeting_id}>{m.title}</option>
					{/each}
				</select>
			</label>
			<fieldset class="field">
				<legend>Events</legend>
				<label class="check"><input type="checkbox" bind:checked={every} />Every event</label>
				{#if !every}
					<div class="types">
						{#each types as t (t)}
							<label class="check small">
								<input type="checkbox" value={t} bind:group={chosen} />{t}
							</label>
						{/each}
					</div>
				{/if}
				<label class="check">
					<input type="checkbox" bind:checked={includeOwn} />Also events you or your agent caused
				</label>
			</fieldset>
		</form>
	{/if}
	{#snippet footer()}
		{#if created?.secret}
			<button class="btn primary" onclick={() => (open = false)}>Done</button>
		{:else}
			<button class="btn" onclick={() => (open = false)}>Cancel</button>
			<button class="btn primary" form="new-webhook" disabled={busy || (!every && !chosen.length)}>
				Create webhook
			</button>
		{/if}
	{/snippet}
</Dialog>

<style>
	.url {
		overflow-wrap: anywhere;
		max-width: 360px;
	}
	tr.off td {
		opacity: 0.6;
	}
	fieldset {
		border: 0;
		padding: 0;
		margin: 0;
	}
	legend {
		padding: 0;
		margin-bottom: 6px;
	}
	.check {
		display: flex;
		align-items: center;
		gap: 8px;
	}
	.types {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(130px, 1fr));
		gap: 4px 10px;
		margin: 4px 0 8px 24px;
	}
	td.end {
		display: flex;
		gap: 6px;
		justify-content: flex-end;
	}
</style>
