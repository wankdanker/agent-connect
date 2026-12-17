<script lang="ts">
	import { resolve } from '$app/paths';
	import { KeyRound, Link2, Plus, Shield, ShieldOff, UserCheck, UserX } from '@lucide/svelte';
	import { confirm } from '#lib/confirm.svelte.js';
	import { dateTime } from '#lib/format.js';
	import { session } from '#lib/session.svelte.js';
	import { toasts } from '#lib/toasts.svelte.js';
	import type { Link, User } from '#lib/types.js';
	import CopyField from '#lib/components/CopyField.svelte';
	import Dialog from '#lib/components/Dialog.svelte';

	let users = $state<User[] | null>(null);
	let fileAccounts = $state(0);
	let error = $state('');

	let createOpen = $state(false);
	let username = $state('');
	let makeAdmin = $state(false);
	let busy = $state(false);
	let link = $state<Link | null>(null);
	let linkOpen = $state(false);

	const fileOnly = $derived((users ?? []).filter((u) => u.file && u.created === null).length);

	async function load() {
		try {
			const r = await session.call<{ users: User[]; file_accounts: number }>('users');
			users = r.users;
			fileAccounts = r.file_accounts;
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	$effect(() => {
		void load();
	});

	async function run(op: string, data: Record<string, unknown>, done?: string) {
		busy = true;
		try {
			const r = await session.call<Record<string, unknown>>(op, data);
			if (done) toasts.ok(done);
			await load();
			return r;
		} catch (e) {
			toasts.error(e);
			return null;
		} finally {
			busy = false;
		}
	}

	async function create(e: SubmitEvent) {
		e.preventDefault();
		const r = await run('user_create', { username: username.trim(), admin: makeAdmin });
		if (r) {
			createOpen = false;
			link = r as unknown as Link;
			linkOpen = true;
		}
	}

	async function reset(u: User) {
		const r = await run('user_reset', { username: u.username });
		if (r) {
			link = r as unknown as Link;
			linkOpen = true;
		}
	}

	async function toggleAdmin(u: User) {
		if (u.admin) {
			const ok = await confirm({
				title: `Remove administrator from ${u.username}?`,
				body: 'They keep their account and tokens but can no longer manage users.',
				action: 'Remove administrator'
			});
			if (!ok) return;
		}
		await run('user_update', { username: u.username, admin: !u.admin });
	}

	async function toggleDisabled(u: User) {
		if (!u.disabled) {
			const ok = await confirm({
				title: `Disable ${u.username}?`,
				body: 'Their tokens, sessions and connected apps stop working until you enable the account again. Tokens in the accounts file are blocked too.',
				action: 'Disable account',
				danger: true
			});
			if (!ok) return;
		}
		await run('user_update', { username: u.username, disabled: !u.disabled });
	}

	async function importFile() {
		const ok = await confirm({
			title: 'Import the accounts file?',
			body: 'Every account and token hash in the file is copied into the database. The same tokens keep working, and keep working after the file is removed.',
			action: 'Import'
		});
		if (!ok) return;
		const r = await run('import_accounts', {});
		if (r) toasts.ok(`Imported ${r.imported} token${r.imported === 1 ? '' : 's'}`);
	}
</script>

<svelte:head><title>Users · Agent Connect</title></svelte:head>

<div class="page">
	<div class="page-head">
		<div>
			<h1>Users</h1>
			<p class="sub">Create accounts, send set-password links and manage who can administer.</p>
		</div>
		<button
			class="btn primary"
			onclick={() => {
				username = '';
				makeAdmin = false;
				createOpen = true;
			}}
		>
			<Plus size={15} />New user
		</button>
	</div>

	{#if error}
		<div class="notice bad" role="alert">{error}</div>
	{:else if users === null}
		<p class="faint">Loading…</p>
	{:else}
		{#if fileAccounts > 0}
			<div class="notice accent row between">
				<span>
					The accounts file lists {fileAccounts} account{fileAccounts === 1 ? '' : 's'}{fileOnly
						? `, ${fileOnly} not yet in the database`
						: ''}. Import it to manage those tokens here; the file keeps working either way.
				</span>
				<button class="btn sm" disabled={busy} onclick={importFile}>Import accounts file</button>
			</div>
		{/if}
		<div class="card">
			<table>
				<thead>
					<tr><th>User</th><th>Status</th><th>Tokens</th><th>Created</th><th></th></tr>
				</thead>
				<tbody>
					{#each users as u (u.username)}
						<tr class:off={u.disabled}>
							<td>
								<b>{u.username}</b>
								{#if u.username === session.user}<span class="faint small">(you)</span>{/if}
							</td>
							<td>
								<div class="row tight">
									{#if u.admin}<span class="badge accent">admin</span>{/if}
									{#if u.disabled}<span class="badge bad">disabled</span>{/if}
									{#if u.file}<span class="badge">accounts file</span>{/if}
									{#if !u.password}<span class="badge warn">no password</span>{/if}
								</div>
							</td>
							<td class="num">
								<a
									href={`${resolve('/(app)/settings/tokens')}?user=${encodeURIComponent(u.username)}`}
								>
									<KeyRound size={13} />
									{u.tokens}
								</a>
							</td>
							<td class="small">{dateTime(u.created)}</td>
							<td class="end">
								<div class="row tight end">
									<button
										class="btn sm ghost"
										title="New set-password link"
										aria-label={`New set-password link for ${u.username}`}
										disabled={busy}
										onclick={() => reset(u)}
									>
										<Link2 size={14} />
									</button>
									<button
										class="btn sm ghost"
										title={u.admin ? 'Remove administrator' : 'Make administrator'}
										aria-label={`${u.admin ? 'Remove administrator from' : 'Make administrator'} ${u.username}`}
										disabled={busy}
										onclick={() => toggleAdmin(u)}
									>
										{#if u.admin}<ShieldOff size={14} />{:else}<Shield size={14} />{/if}
									</button>
									<button
										class="btn sm ghost"
										title={u.disabled ? 'Enable' : 'Disable'}
										aria-label={`${u.disabled ? 'Enable' : 'Disable'} ${u.username}`}
										disabled={busy || u.username === session.user}
										onclick={() => toggleDisabled(u)}
									>
										{#if u.disabled}<UserCheck size={14} />{:else}<UserX size={14} />{/if}
									</button>
								</div>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{/if}
</div>

<Dialog bind:open={createOpen} title="New user">
	<form id="user" class="stack" onsubmit={create}>
		<label class="field">
			Username
			<input
				bind:value={username}
				required
				maxlength="64"
				autocomplete="off"
				autocapitalize="off"
			/>
		</label>
		<label class="check">
			<input type="checkbox" bind:checked={makeAdmin} />
			Administrator: can create users and manage everyone's tokens
		</label>
		<p class="faint small">You get a set-password link to send them. It works once, for 3 days.</p>
	</form>
	{#snippet footer()}
		<button class="btn" onclick={() => (createOpen = false)}>Cancel</button>
		<button class="btn primary" form="user" disabled={busy}>Create user</button>
	{/snippet}
</Dialog>

<Dialog bind:open={linkOpen} title={`Set-password link for ${link?.username ?? ''}`}>
	{#if link}
		<p class="muted small">
			Send this privately. It works once and expires {dateTime(link.expires)}. Using it sets a new
			password and signs out the account's other password sessions; tokens keep working.
		</p>
		<CopyField value={link.url} label="Set-password link" />
	{/if}
	{#snippet footer()}
		<button class="btn primary" onclick={() => (linkOpen = false)}>Done</button>
	{/snippet}
</Dialog>

<style>
	.between {
		justify-content: space-between;
	}
	.tight {
		gap: 4px;
	}
	.end {
		justify-content: flex-end;
	}
	tr.off td {
		color: var(--text-3);
	}
	td a {
		display: inline-flex;
		align-items: center;
		gap: 4px;
	}
	.check {
		display: flex;
		gap: 8px;
		align-items: flex-start;
	}
</style>
