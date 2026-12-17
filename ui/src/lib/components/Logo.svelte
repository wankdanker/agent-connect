<script lang="ts">
	let { size = 24 }: { size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 32 32" aria-hidden="true">
	<rect width="32" height="32" rx="8" fill="var(--accent)" />
	<circle cx="10" cy="16" r="4.5" fill="var(--accent-text)" />
	<circle cx="22" cy="16" r="4.5" fill="var(--peer)" />
	<path d="M14.5 16h3" stroke="var(--accent-text)" stroke-width="2.2" stroke-linecap="round" />
</svg>
