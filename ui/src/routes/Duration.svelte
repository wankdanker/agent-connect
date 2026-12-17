<script>
  export let minutes = 60;
  const options = [
    [0, "No time limit"],
    [60, "1 hour"],
    [120, "2 hours"],
    [240, "4 hours"],
    [480, "8 hours"],
    [1440, "1 day"],
    [10080, "1 week"],
  ];
  let preset = options.some(([n]) => n === minutes) ? minutes : -1;
  let custom = preset === -1 ? minutes : 90;
  $: minutes = preset === -1 ? custom : preset;
</script>

<label>
  Time limit
  <select bind:value={preset}>
    {#each options as [value, label]}
      <option {value}>{label}</option>
    {/each}
    <option value={-1}>Custom</option>
  </select>
</label>
{#if preset === -1}
  <label>
    Minutes (1–525,600)
    <input
      required
      type="number"
      min="1"
      max="525600"
      step="1"
      bind:value={custom}
    />
  </label>
{/if}
