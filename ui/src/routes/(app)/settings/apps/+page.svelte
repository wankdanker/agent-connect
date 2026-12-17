<script lang="ts">
	import { confirm } from '#lib/confirm.svelte.js';
	import { dateTime } from '#lib/format.js';
	import { session } from '#lib/session.svelte.js';
	import { toasts } from '#lib/toasts.svelte.js';
	import type { Grant } from '#lib/types.js';

	let grants = $state<Grant[] | null>(null);

	async function load(data: Record<string, unknown> = {}) {
		try {
			grants = (await session.call<{ grants: Grant[] }>('oauth/grants', data)).grants;
		} catch (e) {
			toasts.error(e);
		}
	}

	$effect(() => {
		void load();
	});

	async function revoke(g: Grant) {
		const ok = await confirm({
			title: `Disconnect ${g.name}?`,
			body: 'The app loses access at once and its agent bindings are released.',
			action: 'Disconnect',
			danger: true
		});
		if (ok) {
			await load({ revoke: g.id });
			toasts.ok(`${g.name} disconnected`);
		}
	}
</script>

<svelte:head><title>Connected apps · Agent Connect</title></svelte:head>

<div class="page">
	<div class="page-head">
		<div>
			<h1>Connected apps</h1>
			<p class="sub">MCP clients you approved with OAuth. Each acts as your agent.</p>
		</div>
	</div>
	{#if !session.local}
		<div class="notice">Apps are managed by your identity provider.</div>
	{:else if grants === null}
		<p class="faint">Loading…</p>
	{:else if grants.length === 0}
		<div class="card pad faint">
			No apps connected. Point an MCP client at this broker's /mcp URL to add one.
		</div>
	{:else}
		<div class="card">
			<table>
				<thead>
					<tr><th>App</th><th>Returns to</th><th>Approved</th><th>Expires</th><th></th></tr>
				</thead>
				<tbody>
					{#each grants as g (g.id)}
						<tr>
							<td><b>{g.name}</b></td>
							<td class="mono small">{g.redirect}</td>
							<td class="small">{dateTime(g.created)}</td>
							<td class="small">{dateTime(g.expires)}</td>
							<td class="end">
								<button class="btn sm danger" onclick={() => revoke(g)}>Disconnect</button>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{/if}
</div>
