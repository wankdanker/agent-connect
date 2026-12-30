<script lang="ts">
	import '../app.css';
	import type { Snippet } from 'svelte';
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { session, setReturn } from '#lib/session.svelte.js';
	import ConfirmHost from '#lib/components/ConfirmHost.svelte';
	import Toasts from '#lib/components/Toasts.svelte';

	let { children }: { children: Snippet } = $props();

	// Pages that work without a session.
	const PUBLIC = ['/(auth)/login', '/(auth)/setup', '/(auth)/activate', '/help'];

	function here() {
		return location.pathname + location.search + location.hash;
	}

	session.onExpired = () => {
		setReturn(here());
		void goto(resolve('/(auth)/login'));
	};

	/** Links issued by earlier consoles: OAuth consent at /?authorize= and invitations at
	 * /#invite=. Moves the address to the current route; true when it did. */
	function legacyLink() {
		const url = new URL(location.href);
		const authorize = url.pathname === '/' && url.searchParams.get('authorize');
		const invite = url.pathname === '/' && new URLSearchParams(url.hash.slice(1)).get('invite');
		if (authorize) {
			history.replaceState(null, '', `/authorize?request=${encodeURIComponent(authorize)}`);
		} else if (invite) {
			history.replaceState(null, '', `/invite#invite=${encodeURIComponent(invite)}`);
		}
		return !!(authorize || invite);
	}

	onMount(() => {
		const moved = legacyLink();
		void session.restore().then(() => {
			if (moved) void goto(here(), { replaceState: true });
		});
		// An invitation opened while the console is already on / only changes the hash.
		const onHash = () => {
			if (session.ready && legacyLink()) void goto(here(), { replaceState: true });
		};
		window.addEventListener('hashchange', onHash);
		// Signing out in another tab signs this one out too.
		const unfollow = session.follow(() => {
			if (!PUBLIC.includes(page.route.id ?? '')) {
				setReturn(here());
				void goto(resolve('/(auth)/login'), { replaceState: true });
			}
		});
		return () => {
			window.removeEventListener('hashchange', onHash);
			unfollow();
		};
	});

	$effect(() => {
		const id = page.route.id ?? '';
		if (session.ready && !session.signedIn && !PUBLIC.includes(id)) {
			setReturn(here());
			void goto(resolve('/(auth)/login'), { replaceState: true });
		}
	});
</script>

{#if session.ready}
	{@render children()}
{:else}
	<div class="booting faint" role="status">Loading…</div>
{/if}

<ConfirmHost />
<Toasts />

<style>
	.booting {
		display: grid;
		place-items: center;
		min-height: 100vh;
	}
</style>
