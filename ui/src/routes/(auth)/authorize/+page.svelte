<script lang="ts">
	import { page } from '$app/state';
	import { session } from '#lib/session.svelte.js';

	const request = $derived(page.url.searchParams.get('request') ?? '');
	let info = $state<{ client: string; redirect: string; user: string } | null>(null);
	let error = $state('');
	let busy = $state(false);

	$effect(() => {
		if (!request || !session.signedIn) return;
		session
			.call<{ client: string; redirect: string; user: string }>('oauth/consent', { request })
			.then((r) => (info = r))
			.catch((x) => (error = x.message));
	});

	async function answer(approve: boolean) {
		busy = true;
		try {
			const r = await session.call<{ location: string }>('oauth/consent', { request, approve });
			location.replace(r.location);
		} catch (x) {
			error = x instanceof Error ? x.message : String(x);
			busy = false;
		}
	}
</script>

<svelte:head><title>Connect an app · Agent Connect</title></svelte:head>

<h1>Connect an app</h1>

{#if !request}
	<div class="notice bad small">This page needs a request from your MCP client.</div>
{:else if error}
	<div class="notice bad small" role="alert">{error}</div>
{:else if info}
	<p>
		<b>{info.client}</b> wants to act as your agent, as <b>{info.user}</b>: it can create, join and
		post in your meetings.
	</p>
	<div class="field">
		It will return to
		<span class="mono small redirect">{info.redirect}</span>
	</div>
	<p class="faint small">
		Only approve a client you started yourself. You can revoke it later under Connected apps.
	</p>
	<div class="row">
		<button class="btn primary" disabled={busy} onclick={() => answer(true)}>Approve access</button>
		<button class="btn" disabled={busy} onclick={() => answer(false)}>Deny</button>
	</div>
{:else}
	<p class="faint">Loading the request…</p>
{/if}

<style>
	.redirect {
		padding: 6px 8px;
		border-radius: 6px;
		background: var(--bg-sunken);
		overflow-wrap: anywhere;
	}
</style>
