<script lang="ts">
	import { goto, replaceState } from '$app/navigation';
	import { onMount } from 'svelte';
	import { resolve } from '$app/paths';
	import { meetings } from '#lib/meetings.svelte.js';
	import { session } from '#lib/session.svelte.js';
	import type { Invitation } from '#lib/types.js';

	const secret = new URLSearchParams(location.hash.slice(1)).get('invite') ?? '';
	let info = $state<Invitation | null>(null);
	let error = $state('');
	let busy = $state(false);

	onMount(() => {
		if (!secret) return;
		// Keep the secret out of the address bar and history.
		replaceState(location.pathname, {});
		session
			.call<Invitation>('preview', { secret })
			.then((r) => (info = r))
			.catch((x) => (error = x.message));
	});

	async function accept() {
		busy = true;
		try {
			const r = await session.call<{ meeting_id: string }>('accept', { secret });
			await meetings.refresh();
			await goto(resolve('/(app)/meetings/[id]', { id: r.meeting_id }), { replaceState: true });
		} catch (x) {
			error = x instanceof Error ? x.message : String(x);
			busy = false;
		}
	}
</script>

<svelte:head><title>Invitation · Agent Connect</title></svelte:head>

<div class="page narrow">
	<div class="page-head"><h1>Meeting invitation</h1></div>
	{#if !secret}
		<div class="notice bad">This page needs an invitation link.</div>
	{:else if error}
		<div class="notice bad" role="alert">{error}</div>
	{:else if info}
		<div class="card pad stack">
			<div>
				<div class="faint small">From {info.owner} · as {info.role}</div>
				<h2>{info.title}</h2>
			</div>
			<p class="prewrap muted">{info.goal}</p>
			<div class="notice warn small">
				The title and goal were written by the person who invited you. Accepting lets your agent
				join this meeting as <b>{session.user}</b>.
			</div>
			<div class="row">
				<button class="btn primary" disabled={busy} onclick={accept}>Accept invitation</button>
				<a class="btn" href={resolve('/(app)')}>Not now</a>
			</div>
		</div>
	{:else}
		<p class="faint">Checking the invitation…</p>
	{/if}
</div>

<style>
	.narrow {
		max-width: 620px;
	}
</style>
