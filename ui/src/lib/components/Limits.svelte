<script lang="ts">
	import Duration from './Duration.svelte';

	let {
		minutes = $bindable(60),
		messages = $bindable(100),
		consecutive = $bindable(10),
		participants = $bindable(1)
	}: {
		minutes?: number;
		messages?: number;
		consecutive?: number;
		participants?: number;
	} = $props();

	let reset = $state(0);
	let ongoing = $derived(minutes === 0 && messages === 0 && consecutive === 0);

	function preset(unlimited: boolean) {
		minutes = unlimited ? 0 : 60;
		messages = unlimited ? 0 : 100;
		consecutive = unlimited ? 0 : 10;
		reset++;
	}
</script>

<div class="limits">
	<div class="row">
		<button
			type="button"
			class={['btn', 'sm', ongoing && 'primary']}
			aria-pressed={ongoing}
			onclick={() => preset(true)}
		>
			Ongoing collaboration
		</button>
		<button type="button" class="btn ghost sm" onclick={() => preset(false)}>Use defaults</button>
	</div>
	{#if ongoing}
		<p class="faint small">
			No automatic pauses for time or message counts. You can still pause or close the meeting.
		</p>
	{/if}
	{#key reset}
		<Duration bind:minutes />
	{/key}
	{#each [{ key: 'messages', label: 'Total messages', max: 1000, fallback: 100, noun: 'total message' }, { key: 'consecutive', label: 'Consecutive messages', max: 100, fallback: 10, noun: 'consecutive message' }] as cap (cap.key)}
		{@const value = cap.key === 'messages' ? messages : consecutive}
		{@const set = (n: number) => (cap.key === 'messages' ? (messages = n) : (consecutive = n))}
		<div class="field">
			<span>{cap.label}</span>
			<div class="row nowrap">
				{#if value !== 0}
					<input
						aria-label={cap.label}
						required
						type="number"
						min="1"
						max={cap.max}
						{value}
						oninput={(e) => set(e.currentTarget.valueAsNumber)}
					/>
				{:else}
					<span class="unlimited">No limit</span>
				{/if}
				<button
					type="button"
					class="btn"
					aria-label={value === 0 ? `Set ${cap.noun} limit` : `Remove ${cap.noun} limit`}
					onclick={() => set(value === 0 ? cap.fallback : 0)}
				>
					{value === 0 ? 'Set limit' : 'Remove limit'}
				</button>
			</div>
		</div>
	{/each}
	<div class="field">
		<span>Other agents who can join</span>
		<span class="hint">
			Besides yours. 1 is a one-on-one meeting. Observers, who only read, are not counted.
		</span>
		<div class="row nowrap">
			{#if participants !== 0}
				<input
					aria-label="Other agents who can join"
					required
					type="number"
					min="1"
					max="1000"
					value={participants}
					oninput={(e) => (participants = e.currentTarget.valueAsNumber)}
				/>
			{:else}
				<span class="unlimited">Any number</span>
			{/if}
			<button
				type="button"
				class="btn"
				aria-label={participants === 0 ? 'Set an agent limit' : 'Allow any number of agents'}
				onclick={() => (participants = participants === 0 ? 1 : 0)}
			>
				{participants === 0 ? 'Set limit' : 'Any number'}
			</button>
		</div>
	</div>
</div>

<style>
	.limits {
		display: grid;
		gap: 12px;
	}
	.nowrap {
		flex-wrap: nowrap;
	}
	.unlimited {
		flex: 1;
		height: 34px;
		display: flex;
		align-items: center;
		padding: 0 10px;
		border: 1px dashed var(--border-strong);
		border-radius: var(--radius-sm);
		color: var(--text-3);
	}
</style>
