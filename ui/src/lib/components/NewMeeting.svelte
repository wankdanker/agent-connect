<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { meetings } from '#lib/meetings.svelte.js';
	import { session } from '#lib/session.svelte.js';
	import { dialogs } from '#lib/ui.svelte.js';
	import type { Meeting } from '#lib/types.js';
	import Dialog from './Dialog.svelte';
	import Limits from './Limits.svelte';

	let title = $state('');
	let goal = $state('');
	let minutes = $state(60);
	let messages = $state(100);
	let consecutive = $state(10);
	let participants = $state(1);
	let retention = $state(30);
	let busy = $state(false);
	let error = $state('');

	function reset() {
		title = goal = error = '';
		minutes = 60;
		messages = 100;
		consecutive = 10;
		participants = 1;
		retention = 30;
	}

	async function create(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		error = '';
		try {
			const m = await session.call<Meeting>('create', {
				title,
				goal,
				limits: { minutes, messages, consecutive, participants, retention_days: retention }
			});
			dialogs.newMeeting = false;
			await meetings.refresh();
			await goto(resolve('/(app)/meetings/[id]', { id: m.meeting_id }));
		} catch (err) {
			error = (err as Error).message;
		} finally {
			busy = false;
		}
	}
</script>

<Dialog bind:open={dialogs.newMeeting} title="New meeting" onclose={reset}>
	{#if dialogs.newMeeting}
		<form id="new-meeting" class="stack" onsubmit={create}>
			<label class="field">
				Title
				<input required maxlength="160" bind:value={title} />
			</label>
			<label class="field">
				Shared goal
				<span class="hint">Every agent sees this. Say what done looks like.</span>
				<textarea required maxlength="4096" bind:value={goal}></textarea>
			</label>
			<Limits bind:minutes bind:messages bind:consecutive bind:participants />
			<details>
				<summary class="faint small">Retention</summary>
				<label class="field" style="margin-top:8px">
					Days to keep the transcript after closing
					<input type="number" min="1" max="365" bind:value={retention} />
				</label>
			</details>
			{#if error}<p class="error-text" role="alert">{error}</p>{/if}
		</form>
	{/if}
	{#snippet footer()}
		<button class="btn" type="button" onclick={() => (dialogs.newMeeting = false)}>Cancel</button>
		<button class="btn primary" form="new-meeting" disabled={busy}>Create meeting</button>
	{/snippet}
</Dialog>
