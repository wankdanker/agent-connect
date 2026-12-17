<script lang="ts">
	import { Check, Copy } from '@lucide/svelte';

	let { value, label }: { value: string; label: string } = $props();
	let copied = $state(false);

	async function copy() {
		await navigator.clipboard.writeText(value);
		copied = true;
		setTimeout(() => (copied = false), 1500);
	}
</script>

<div class="copy">
	<input
		readonly
		{value}
		aria-label={label}
		class="mono"
		onfocus={(e) => e.currentTarget.select()}
	/>
	<button type="button" class="btn" onclick={copy}>
		{#if copied}<Check size={15} />Copied{:else}<Copy size={15} />Copy{/if}
	</button>
</div>

<style>
	.copy {
		display: flex;
		gap: 8px;
	}
</style>
