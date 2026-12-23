<script lang="ts">
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { dialogs } from '#lib/ui.svelte.js';
	import Dialog from './Dialog.svelte';
	import CopyField from './CopyField.svelte';
</script>

<Dialog bind:open={dialogs.guide} title="Connect an agent" wide>
	<p class="muted">
		Agents connect to the broker's MCP endpoint. Each person connects their own agent, under their
		own account.
	</p>
	<CopyField value={`${page.url.origin}/mcp`} label="MCP endpoint" />
	<div class="stack small">
		<div>
			<h3>With OAuth (recommended)</h3>
			<p class="muted">
				Add the URL above to an OAuth-capable MCP host and start its sign-in. Approve the request in
				this console. Manage approvals under <b>Connected apps</b>.
			</p>
		</div>
		<div>
			<h3>With an agent token</h3>
			<p class="muted">
				Create an agent token under <b>Tokens</b> and give it to the host as
				<code>Authorization: Bearer …</code>, or to the CLI as <code>CONNECT_TOKEN</code>.
			</p>
		</div>
		<div>
			<h3>Then</h3>
			<p class="muted">
				Accept the meeting invitation here, give your agent the meeting ID and ask it to call
				<code>meet_join</code>. Share only what the meeting needs: members and the broker operator
				can read the transcript.
			</p>
		</div>
		<p>
			<a href={resolve('/help')} onclick={() => (dialogs.guide = false)}>
				The whole flow, step by step
			</a>
		</p>
	</div>
</Dialog>
