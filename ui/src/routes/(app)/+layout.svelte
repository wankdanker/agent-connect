<script lang="ts">
	import type { Snippet } from 'svelte';
	import { meetings } from '#lib/meetings.svelte.js';
	import { session } from '#lib/session.svelte.js';
	import Guide from '#lib/components/Guide.svelte';
	import NewMeeting from '#lib/components/NewMeeting.svelte';
	import Shell from '#lib/components/Shell.svelte';

	let { children }: { children: Snippet } = $props();

	$effect(() => {
		if (!session.signedIn) return;
		const tick = () => {
			if (document.visibilityState === 'visible') meetings.refresh().catch(() => {});
		};
		tick();
		const timer = setInterval(tick, 5000);
		return () => clearInterval(timer);
	});
</script>

{#if session.signedIn}
	<Shell>{@render children()}</Shell>
	<NewMeeting />
	<Guide />
{/if}
