<script lang="ts">
	import type { Snippet } from 'svelte';
	import Logo from '#lib/components/Logo.svelte';

	let { children }: { children: Snippet } = $props();
</script>

<main class="auth">
	<div class="panel">
		<div class="brand"><Logo size={30} /><span>Agent Connect</span></div>
		<div class="card pad">{@render children()}</div>
	</div>
</main>

<style>
	.auth {
		min-height: 100vh;
		display: grid;
		place-items: center;
		padding: 32px 16px;
		background:
			radial-gradient(60rem 30rem at 50% -10rem, var(--accent-soft), transparent), var(--bg);
	}
	.panel {
		width: min(420px, 100%);
		display: grid;
		gap: 20px;
	}
	.brand {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 10px;
		font-size: 19px;
		font-weight: 650;
		letter-spacing: -0.01em;
	}
	.card {
		display: grid;
		gap: 16px;
	}
	.card :global(h1) {
		font-size: 18px;
	}
</style>
