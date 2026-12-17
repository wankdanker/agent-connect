<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { Plus } from '@lucide/svelte';
	import { confirm } from '#lib/confirm.svelte.js';
	import { dateTime } from '#lib/format.js';
	import { session } from '#lib/session.svelte.js';
	import { toasts } from '#lib/toasts.svelte.js';
	import type { CreatedToken, Token } from '#lib/types.js';
	import CopyField from '#lib/components/CopyField.svelte';
	import Dialog from '#lib/components/Dialog.svelte';

	// Administrators manage another account's tokens with ?user=name.
	const user = $derived(page.url.searchParams.get('user') || session.user);
	const mine = $derived(user === session.user);

	let tokens = $state<Token[] | null>(null);
	let error = $state('');

	let open = $state(false);
	let name = $state('');
	let kind = $state<'agent' | 'human'>('agent');
	let source = $state<'generate' | 'token' | 'sha256'>('generate');
	let value = $state('');
	let busy = $state(false);
	let created = $state<CreatedToken | null>(null);

	const origin = location.origin;

	async function load() {
		try {
			tokens = (await session.call<{ tokens: Token[] }>('tokens', mine ? {} : { user })).tokens;
			error = '';
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	$effect(() => {
		void user;
		tokens = null;
		void load();
	});

	function start() {
		name = '';
		kind = 'agent';
		source = 'generate';
		value = '';
		created = null;
		open = true;
	}

	async function create(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		try {
			const v = value.trim();
			created = await session.call<CreatedToken>('token_create', {
				name: name.trim(),
				kind,
				...(mine ? {} : { user }),
				...(source === 'token' ? { token: v } : {}),
				...(source === 'sha256' ? { sha256: v.toLowerCase() } : {})
			});
			value = '';
			await load();
			if (!created.token) {
				open = false;
				toasts.ok('Token saved. The existing value now works from the database.');
			}
		} catch (x) {
			toasts.error(x);
		} finally {
			busy = false;
		}
	}

	async function revoke(t: Token) {
		const ok = await confirm({
			title: `Revoke “${t.name}”?`,
			body:
				t.kind === 'agent'
					? 'Agents using it stop working at once and its meeting bindings are released.'
					: 'Console sessions started with it end at once.',
			action: 'Revoke token',
			danger: true
		});
		if (!ok) return;
		try {
			await session.call('token_revoke', { id: t.id });
			toasts.ok('Token revoked');
			await load();
		} catch (x) {
			toasts.error(x);
		}
	}
</script>

<svelte:head><title>Tokens · Agent Connect</title></svelte:head>

<div class="page">
	<div class="page-head">
		<div>
			<h1>{mine ? 'Tokens' : `Tokens for ${user}`}</h1>
			<p class="sub">
				Agent tokens let an MCP client act as {mine ? 'you' : user}. Human tokens sign in to this
				console.
				{#if !mine}<a href={resolve('/(app)/admin/users')}>Back to users</a>{/if}
			</p>
		</div>
		{#if session.local}
			<button class="btn primary" onclick={start}><Plus size={15} />New token</button>
		{/if}
	</div>

	{#if !session.local}
		<div class="notice">Credentials are managed by your identity provider.</div>
	{:else if error}
		<div class="notice bad" role="alert">{error}</div>
	{:else if tokens === null}
		<p class="faint">Loading…</p>
	{:else if tokens.length === 0}
		<div class="card pad faint">No tokens yet.</div>
	{:else}
		{#if tokens.some((t) => t.file)}
			<div class="notice small">
				Entries marked <b>Accounts file</b> come from the broker's token file and keep working as
				long as that file is mounted.
				{#if session.admin}An administrator can copy them into the database from Users → Import.{/if}
			</div>
		{/if}
		<div class="card">
			<table>
				<thead>
					<tr><th>Name</th><th>Kind</th><th>Created</th><th>By</th><th></th></tr>
				</thead>
				<tbody>
					{#each tokens as t (t.id ?? `file-${t.kind}`)}
						<tr>
							<td><b>{t.name}</b></td>
							<td><span class={['badge', t.kind === 'human' && 'accent']}>{t.kind}</span></td>
							<td class="small">{t.file ? '—' : dateTime(t.created)}</td>
							<td class="small">{t.created_by ?? '—'}</td>
							<td class="end">
								{#if t.file}
									<span class="badge">Accounts file</span>
								{:else}
									<button class="btn sm danger" onclick={() => revoke(t)}>Revoke</button>
								{/if}
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{/if}
</div>

<Dialog bind:open title={created?.token ? 'Copy your token' : 'New token'}>
	{#if created?.token}
		<div class="notice warn small">
			This is the only time the token is shown. Store it in your agent's secret store.
		</div>
		<CopyField value={created.token} label={`${created.kind} token “${created.name}”`} />
		{#if created.kind === 'agent'}
			<p class="muted small">
				Point the MCP client at <span class="mono">{origin}/mcp</span> with the header
				<span class="mono">Authorization: Bearer &lt;token&gt;</span>.
			</p>
		{/if}
	{:else}
		<form id="token" class="stack" onsubmit={create}>
			<label class="field">
				Name <span class="hint">Where it is used, such as “laptop Claude Code”</span>
				<input bind:value={name} required maxlength="80" />
			</label>
			<div class="field">
				Kind
				<div class="segmented" role="tablist" aria-label="Kind">
					<button
						type="button"
						role="tab"
						aria-selected={kind === 'agent'}
						onclick={() => (kind = 'agent')}
					>
						Agent
					</button>
					<button
						type="button"
						role="tab"
						aria-selected={kind === 'human'}
						onclick={() => (kind = 'human')}
					>
						Human
					</button>
				</div>
			</div>
			{#if session.admin}
				<label class="field">
					Value
					<select bind:value={source} aria-label="Value">
						<option value="generate">Generate a new token</option>
						<option value="token">Use an existing token</option>
						<option value="sha256">Use an existing token's SHA-256</option>
					</select>
					<span class="hint">
						Carry over a credential people already use, such as one from the accounts file. It is
						stored as a SHA-256 digest, like the file.
					</span>
				</label>
				{#if source !== 'generate'}
					<label class="field">
						{source === 'token' ? 'Existing token' : 'SHA-256 (64 hex characters)'}
						<input
							type={source === 'token' ? 'password' : 'text'}
							class="mono"
							bind:value
							required
							autocomplete="off"
							spellcheck="false"
							minlength={source === 'token' ? 32 : 64}
							maxlength={source === 'token' ? 512 : 64}
							pattern={source === 'sha256' ? '[0-9a-fA-F]{64}' : undefined}
						/>
					</label>
				{/if}
			{/if}
		</form>
	{/if}
	{#snippet footer()}
		{#if created?.token}
			<button class="btn primary" onclick={() => (open = false)}>Done</button>
		{:else}
			<button class="btn" onclick={() => (open = false)}>Cancel</button>
			<button class="btn primary" form="token" disabled={busy}>
				{source === 'generate' ? 'Create token' : 'Save token'}
			</button>
		{/if}
	{/snippet}
</Dialog>
