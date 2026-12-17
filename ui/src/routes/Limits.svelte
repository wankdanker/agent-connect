<script>
  import Duration from "./Duration.svelte";
  export let minutes = 60;
  export let messages = 100;
  export let consecutive = 10;
  let reset = 0;
  $: ongoing = minutes === 0 && messages === 0 && consecutive === 0;
  function preset(unlimited) {
    minutes = unlimited ? 0 : 60;
    messages = unlimited ? 0 : 100;
    consecutive = unlimited ? 0 : 10;
    reset++;
  }
</script>

<div class="row">
  <button
    type="button"
    class:active={ongoing}
    aria-pressed={ongoing}
    on:click={() => preset(true)}
  >
    Ongoing collaboration
  </button>
  <button type="button" class="plain" on:click={() => preset(false)}>
    Use defaults
  </button>
</div>
{#if ongoing}
  <p>
    No automatic pauses for time or message counts. You can still pause or close
    the meeting manually.
  </p>
{/if}
{#key reset}
  <Duration bind:minutes />
{/key}
<div class="cap">
  Total messages
  <span class="row">
    {#if messages !== 0}
      <input
        aria-label="Total messages"
        required
        type="number"
        min="1"
        max="1000"
        bind:value={messages}
      />
    {:else}<span>No limit</span>{/if}
    <button
      type="button"
      aria-label={messages === 0
        ? "Set total message limit"
        : "Remove total message limit"}
      on:click={() => (messages = messages === 0 ? 100 : 0)}
    >
      {messages === 0 ? "Set limit" : "Remove limit"}
    </button>
  </span>
</div>
<div class="cap">
  Consecutive messages
  <span class="row">
    {#if consecutive !== 0}
      <input
        aria-label="Consecutive messages"
        required
        type="number"
        min="1"
        max="100"
        bind:value={consecutive}
      />
    {:else}<span>No limit</span>{/if}
    <button
      type="button"
      aria-label={consecutive === 0
        ? "Set consecutive message limit"
        : "Remove consecutive message limit"}
      on:click={() => (consecutive = consecutive === 0 ? 10 : 0)}
    >
      {consecutive === 0 ? "Set limit" : "Remove limit"}
    </button>
  </span>
</div>

<style>
  .cap {
    margin: 12px 0;
    font-size: 13px;
  }
  input,
  .row span {
    flex: 1;
  }
  .cap .row {
    margin-top: 5px;
  }
  .cap input {
    margin-top: 0;
  }
  p {
    font-size: 13px;
    margin: 8px 0;
  }
</style>
