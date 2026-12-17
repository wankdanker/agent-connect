<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { post } from '#lib/api.js';
	import { session } from '#lib/session.svelte.js';

	const code = new URLSearchParams(location.hash.slice(1)).get('code') ?? '';
	let user = $state('');
	let password = $state('');
	let again = $state('');
	let error = $state('');
	let busy = $state(false);

	$effect(() => {
		if (!code) return;
		post<{ user: string }>('/auth/activate', { code })
			.then((r) => (user = r.user))
			.catch((x) => (error = x.message));
	});

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		if (password !== again) {
			error = 'The passwords do not match.';
			return;
		}
		busy = true;
		error = '';
		try {
			const r = await post<{ session: string }>('/auth/activate', { code, password });
			await session.begin(r.session, true);
			await goto(resolve('/(app)'), { replaceState: true });
		} catch (x) {
			error = x instanceof Error ? x.message : String(x);
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>Set your password · Agent Connect</title></svelte:head>

<h1>Set your password</h1>

{#if !code}
	<div class="notice bad small">This page needs the link your administrator sent you.</div>
{:else if user}
	<p class="muted small">Choose a password for <b>{user}</b>. The link works once.</p>
	<form class="stack" onsubmit={submit}>
		<input type="text" value={user} autocomplete="username" hidden readonly />
		<label class="field">
			New password <span class="hint">8 characters or more</span>
			<input
				type="password"
				bind:value={password}
				autocomplete="new-password"
				minlength="8"
				required
			/>
		</label>
		<label class="field">
			Repeat password
			<input type="password" bind:value={again} autocomplete="new-password" required />
		</label>
		{#if error}<div class="notice bad small" role="alert">{error}</div>{/if}
		<button class="btn primary" disabled={busy}>Set password and sign in</button>
	</form>
{:else if error}
	<div class="notice bad small" role="alert">{error}</div>
{:else}
	<p class="faint">Checking the link…</p>
{/if}
