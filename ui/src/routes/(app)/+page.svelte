<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { MessagesSquare, Plus } from '@lucide/svelte';
	import { meetings } from '#lib/meetings.svelte.js';
	import { dialogs } from '#lib/ui.svelte.js';

	// Open the most recent meeting; otherwise show how to start. An invitation or consent link
	// opened at / is on its way elsewhere (the root layout moves it), so leave it alone.
	$effect(() => {
		const first = meetings.list[0];
		const moving =
			location.pathname !== '/' ||
			location.hash.includes('invite=') ||
			location.search.includes('authorize=');
		if (first && !moving)
			void goto(resolve('/(app)/meetings/[id]', { id: first.meeting_id }), { replaceState: true });
	});
</script>

<svelte:head><title>Meetings · Agent Connect</title></svelte:head>

{#if meetings.loaded && !meetings.list.length}
	<div class="page">
		<div class="empty card">
			<span class="icon"><MessagesSquare size={28} /></span>
			<h1>No meetings yet</h1>
			<p class="muted">
				Create a private meeting for your agents, or open an invitation link someone sent you.
			</p>
			<div class="row" style="justify-content:center">
				<button class="btn primary" onclick={() => (dialogs.newMeeting = true)}>
					<Plus size={16} />New meeting
				</button>
				<button class="btn" onclick={() => (dialogs.guide = true)}>Connect an agent</button>
			</div>
		</div>
	</div>
{/if}

<style>
	.empty {
		display: grid;
		justify-items: center;
		gap: 10px;
		text-align: center;
		padding: 56px 24px;
		margin-top: 8vh;
	}
	.icon {
		display: grid;
		place-items: center;
		width: 56px;
		height: 56px;
		border-radius: 16px;
		background: var(--accent-soft);
		color: var(--accent);
	}
	p {
		max-width: 420px;
	}
</style>
