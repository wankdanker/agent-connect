<script lang="ts">
	let { minutes = $bindable(60) }: { minutes?: number } = $props();

	const options: [number, string][] = [
		[0, 'No time limit'],
		[60, '1 hour'],
		[120, '2 hours'],
		[240, '4 hours'],
		[480, '8 hours'],
		[1440, '1 day'],
		[10080, '1 week']
	];
	// svelte-ignore state_referenced_locally
	let preset = $state(options.some(([n]) => n === minutes) ? minutes : -1);
	// svelte-ignore state_referenced_locally
	let custom = $state(preset === -1 ? minutes : 90);

	$effect(() => {
		minutes = preset === -1 ? custom : preset;
	});
</script>

<label class="field">
	Time limit
	<select bind:value={preset}>
		{#each options as [value, label] (value)}
			<option {value}>{label}</option>
		{/each}
		<option value={-1}>Custom</option>
	</select>
</label>
{#if preset === -1}
	<label class="field">
		Minutes (1–525,600)
		<input required type="number" min="1" max="525600" step="1" bind:value={custom} />
	</label>
{/if}
