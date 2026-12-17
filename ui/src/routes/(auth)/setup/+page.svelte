<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { post } from '#lib/api.js';
	import { session } from '#lib/session.svelte.js';

	const code = new URLSearchParams(location.hash.slice(1)).get('code') ?? '';
	let username = $state('');
	let password = $state('');
	let again = $state('');
	let error = $state('');
	let busy = $state(false);

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		if (password !== again) {
			error = 'The passwords do not match.';
			return;
		}
		busy = true;
		error = '';
		try {
			const r = await post<{ session: string }>('/auth/setup', {
				code,
				username: username.trim(),
				password
			});
			await session.begin(r.session, true);
			await goto(resolve('/(app)/admin/users'), { replaceState: true });
		} catch (x) {
			error = x instanceof Error ? x.message : String(x);
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>Set up · Agent Connect</title></svelte:head>

<h1>Create the first administrator</h1>

{#if !code}
	<div class="notice bad small">
		This page needs the setup link from the server log. It looks like
		<span class="mono">/setup#code=setup_…</span>
	</div>
{:else}
	<p class="muted small">
		Administrators create accounts and tokens for other people. If you already use this broker
		through the accounts file, enter that same username: your existing tokens keep working.
	</p>
	<form class="stack" onsubmit={submit}>
		<label class="field">
			Username
			<input bind:value={username} autocomplete="username" required autocapitalize="off" />
		</label>
		<label class="field">
			Password <span class="hint">8 characters or more</span>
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
		<button class="btn primary" disabled={busy}>Create administrator</button>
	</form>
{/if}
