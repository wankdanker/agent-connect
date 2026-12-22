<script lang="ts">
	import { confirmation } from '#lib/confirm.svelte.js';
	import Dialog from './Dialog.svelte';

	let open = $derived(!!confirmation.current);
</script>

{#if confirmation.current}
	{@const c = confirmation.current}
	<Dialog {open} centered title={c.title} onclose={() => confirmation.answer(false)}>
		<p class="muted">{c.body}</p>
		{#snippet footer()}
			<button class="btn" onclick={() => confirmation.answer(false)}>Cancel</button>
			<button
				class={['btn', c.danger ? 'danger' : 'primary']}
				onclick={() => confirmation.answer(true)}
			>
				{c.action}
			</button>
		{/snippet}
	</Dialog>
{/if}
