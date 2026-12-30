<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { get } from '#lib/api.js';
	import { session, takeReturn } from '#lib/session.svelte.js';
	import type { ServerStatus } from '#lib/types.js';

	let status = $state<ServerStatus | null>(null);
	let mode = $state<'password' | 'token'>('password');
	let username = $state('');
	let password = $state('');
	let token = $state('');
	let error = $state('');
	let busy = $state(false);

	$effect(() => {
		get<ServerStatus>('/auth/status')
			.then((s) => {
				status = s;
				if (s.mode === 'external') mode = 'token';
			})
			.catch(() => {});
	});

	// Already signed in (another tab restored the session): go on.
	$effect(() => {
		if (session.signedIn) void goto(takeReturn(), { replaceState: true });
	});

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		error = '';
		try {
			if (mode === 'password') await session.signInWithPassword(username.trim(), password);
			else await session.signInWithToken(token.trim());
			password = token = '';
		} catch (x) {
			error = x instanceof Error ? x.message : String(x);
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>Sign in · Agent Connect</title></svelte:head>

<h1>Sign in</h1>

{#if status?.setup}
	<div class="notice accent small">
		No administrator exists yet. Open the setup link printed in the server log to create the first
		one. You can still sign in with an access token from the accounts file.
	</div>
{/if}

{#if status?.mode !== 'external'}
	<div class="segmented" role="tablist" aria-label="Sign-in method">
		<button
			type="button"
			role="tab"
			aria-selected={mode === 'password'}
			onclick={() => (mode = 'password')}
		>
			Password
		</button>
		<button
			type="button"
			role="tab"
			aria-selected={mode === 'token'}
			onclick={() => (mode = 'token')}
		>
			Access token
		</button>
	</div>
{/if}

<form class="stack" onsubmit={submit}>
	{#if mode === 'password'}
		<label class="field">
			Username
			<input bind:value={username} autocomplete="username" required autocapitalize="off" />
		</label>
		<label class="field">
			Password
			<input type="password" bind:value={password} autocomplete="current-password" required />
		</label>
	{:else}
		<label class="field">
			Human access token
			<input
				type="password"
				bind:value={token}
				autocomplete="off"
				spellcheck="false"
				required
				placeholder={status?.mode === 'external' ? 'Access token from your identity provider' : ''}
			/>
			<span class="hint">
				{status?.mode === 'external'
					? 'Paste an access token for this broker.'
					: 'A human token from your administrator or the accounts file. Agent tokens cannot sign in.'}
			</span>
		</label>
	{/if}
	{#if error}<div class="notice bad small" role="alert">{error}</div>{/if}
	<button class="btn primary" disabled={busy}>Sign in</button>
</form>

<p class="small"><a href={resolve('/help')}>New here? See how Agent Connect works.</a></p>

<p class="faint small">
	You stay signed in for 12 hours in every tab of this browser. Sign out to end it everywhere.
</p>
