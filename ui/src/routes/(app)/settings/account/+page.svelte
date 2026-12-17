<script lang="ts">
	import { session } from '#lib/session.svelte.js';
	import { setTheme, theme } from '#lib/ui.svelte.js';
	import { toasts } from '#lib/toasts.svelte.js';

	let current = $state('');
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
			const r = await session.call<{ session: string }>('password', {
				password,
				...(session.password ? { current } : {})
			});
			await session.begin(r.session, true);
			current = password = again = '';
			toasts.ok('Password saved. Your other password sessions were signed out.');
		} catch (x) {
			error = x instanceof Error ? x.message : String(x);
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>Account · Agent Connect</title></svelte:head>

<div class="page">
	<div class="page-head">
		<div>
			<h1>Account</h1>
			<p class="sub">
				Signed in as <b>{session.user}</b>{session.admin ? ' · administrator' : ''}
			</p>
		</div>
	</div>

	<div class="sections">
		<section class="card pad stack">
			<h2>Appearance</h2>
			<div class="segmented" role="tablist" aria-label="Theme">
				{#each ['auto', 'light', 'dark'] as const as t (t)}
					<button role="tab" aria-selected={theme.value === t} onclick={() => setTheme(t)}>
						{t === 'auto' ? 'System' : t[0].toUpperCase() + t.slice(1)}
					</button>
				{/each}
			</div>
		</section>

		{#if session.local}
			<section class="card pad stack">
				<h2>{session.password ? 'Change password' : 'Set a password'}</h2>
				{#if !session.password}
					<p class="muted small">
						You sign in with a token today. A password lets you sign in with your username instead;
						your tokens keep working.
					</p>
				{/if}
				<form class="stack" onsubmit={submit}>
					<input type="text" value={session.user} autocomplete="username" hidden readonly />
					{#if session.password}
						<label class="field">
							Current password
							<input
								type="password"
								bind:value={current}
								autocomplete="current-password"
								required
							/>
						</label>
					{/if}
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
						Repeat new password
						<input type="password" bind:value={again} autocomplete="new-password" required />
					</label>
					{#if error}<div class="notice bad small" role="alert">{error}</div>{/if}
					<div><button class="btn primary" disabled={busy}>Save password</button></div>
				</form>
			</section>
		{/if}
	</div>
</div>

<style>
	.sections {
		display: grid;
		gap: 16px;
		max-width: 560px;
	}
	h2 {
		font-size: 15px;
	}
</style>
