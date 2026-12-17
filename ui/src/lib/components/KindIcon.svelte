<script lang="ts">
	import { CircleQuestionMark, Pin, Scale, SquareCheckBig } from '@lucide/svelte';

	let { kind, size = 15 }: { kind: string; size?: number } = $props();
</script>

{#if kind === 'question'}<CircleQuestionMark {size} />{:else if kind === 'decision'}<Scale
		{size}
	/>{:else if kind === 'fact'}<Pin {size} />{:else}<SquareCheckBig {size} />{/if}
