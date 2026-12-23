<script lang="ts">
	import type { Snippet } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import {
		BookOpen,
		CircleHelp,
		Webhook,
		KeyRound,
		LogOut,
		Menu,
		Monitor,
		Moon,
		Plug,
		Plus,
		Sun,
		UserCog,
		Users
	} from '@lucide/svelte';
	import { meetings } from '#lib/meetings.svelte.js';
	import { session } from '#lib/session.svelte.js';
	import { toasts } from '#lib/toasts.svelte.js';
	import { dialogs, setTheme, theme } from '#lib/ui.svelte.js';
	import { initials } from '#lib/format.js';
	import Logo from './Logo.svelte';

	let { children }: { children: Snippet } = $props();
	let mobileOpen = $state(false);

	const path = $derived(page.url.pathname);

	$effect(() => {
		void path;
		mobileOpen = false;
	});

	function cycleTheme() {
		setTheme(theme.value === 'auto' ? 'dark' : theme.value === 'dark' ? 'light' : 'auto');
	}

	async function signOut() {
		try {
			await session.signOut();
		} catch (e) {
			toasts.error(e);
		}
		meetings.reset();
		await goto(resolve('/(auth)/login'));
	}

	function stateDot(state: string) {
		return state === 'OPEN' ? 'ok' : state === 'PAUSED' ? 'warn' : '';
	}
</script>

<div class="shell">
	<header class="mobile-bar">
		<button class="btn ghost icon" onclick={() => (mobileOpen = !mobileOpen)} aria-label="Menu">
			<Menu size={18} />
		</button>
		<a href={resolve('/(app)')} class="brand"><Logo size={22} />Agent Connect</a>
	</header>

	<aside class:open={mobileOpen}>
		<a href={resolve('/(app)')} class="brand top"><Logo size={26} /><span>Agent Connect</span></a>

		<button class="btn primary new" onclick={() => (dialogs.newMeeting = true)}>
			<Plus size={16} />New meeting
		</button>

		<nav aria-label="Main">
			<div class="section">Meetings</div>
			{#each meetings.list as m (m.meeting_id)}
				{@const href = resolve('/(app)/meetings/[id]', { id: m.meeting_id })}
				<a
					{href}
					class="item meeting"
					aria-current={path === href ? 'page' : undefined}
					title={`${m.title} (${m.state.toLowerCase()})`}
				>
					<span class={['dot', stateDot(m.state)]}></span>
					<span class="ellipsis">{m.title}</span>
				</a>
			{:else}
				<div class="none faint">{meetings.loaded ? 'No meetings yet' : 'Loading…'}</div>
			{/each}

			<div class="section">Account</div>
			<a
				href={resolve('/(app)/settings/tokens')}
				class="item"
				aria-current={path.startsWith('/settings/tokens') ? 'page' : undefined}
			>
				<KeyRound size={16} />Tokens
			</a>
			<a
				href={resolve('/(app)/settings/webhooks')}
				class="item"
				aria-current={path.startsWith('/settings/webhooks') ? 'page' : undefined}
			>
				<Webhook size={16} />Webhooks
			</a>
			{#if session.local}
				<a
					href={resolve('/(app)/settings/apps')}
					class="item"
					aria-current={path.startsWith('/settings/apps') ? 'page' : undefined}
				>
					<Plug size={16} />Connected apps
				</a>
				<a
					href={resolve('/(app)/settings/account')}
					class="item"
					aria-current={path.startsWith('/settings/account') ? 'page' : undefined}
				>
					<UserCog size={16} />Account
				</a>
			{/if}
			{#if session.admin}
				<div class="section">Administration</div>
				<a
					href={resolve('/(app)/admin/users')}
					class="item"
					aria-current={path.startsWith('/admin/users') ? 'page' : undefined}
				>
					<Users size={16} />Users
				</a>
			{/if}
			<button class="item" onclick={() => (dialogs.guide = true)}>
				<BookOpen size={16} />Connect an agent
			</button>
			<a href={resolve('/help')} class="item" aria-current={path === '/help' ? 'page' : undefined}>
				<CircleHelp size={16} />How it works
			</a>
		</nav>

		<div class="foot">
			<a href={resolve('/(app)/settings/account')} class="user" title="Your account">
				<span class="avatar">{initials(session.user)}</span>
				<span class="who">
					<span class="ellipsis">{session.user}</span>
					<span class="faint role">{session.admin ? 'Administrator' : 'Member'}</span>
				</span>
			</a>
			<button
				class="btn ghost icon"
				onclick={cycleTheme}
				title={`Theme: ${theme.value}`}
				aria-label="Toggle theme"
			>
				{#if theme.value === 'light'}<Sun size={16} />{:else if theme.value === 'dark'}<Moon
						size={16}
					/>{:else}<Monitor size={16} />{/if}
			</button>
			<button class="btn ghost icon" onclick={signOut} aria-label="Sign out" title="Sign out">
				<LogOut size={16} />
			</button>
		</div>
	</aside>
	{#if mobileOpen}
		<button class="scrim" aria-label="Close menu" onclick={() => (mobileOpen = false)}></button>
	{/if}

	<main>{@render children()}</main>
</div>

<style>
	.shell {
		display: flex;
		min-height: 100vh;
	}
	aside {
		position: sticky;
		top: 0;
		height: 100vh;
		width: var(--sidebar-w);
		flex-shrink: 0;
		display: flex;
		flex-direction: column;
		gap: 12px;
		padding: 14px 10px 10px;
		background: var(--bg-elev);
		border-right: 1px solid var(--border);
	}
	.brand {
		display: flex;
		align-items: center;
		gap: 9px;
		font-weight: 650;
		color: var(--text);
		letter-spacing: -0.01em;
	}
	.brand:hover {
		text-decoration: none;
	}
	.brand.top {
		padding: 2px 8px 4px;
		font-size: 15px;
	}
	.new {
		margin: 0 4px;
	}
	nav {
		flex: 1;
		overflow-y: auto;
		display: flex;
		flex-direction: column;
		gap: 1px;
		margin: 0 -2px;
		padding: 0 2px;
	}
	.section {
		margin: 14px 10px 4px;
		font-size: 11px;
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		color: var(--text-3);
	}
	.item {
		display: flex;
		align-items: center;
		gap: 9px;
		height: 32px;
		padding: 0 10px;
		border: 0;
		border-radius: var(--radius-sm);
		background: none;
		color: var(--text-2);
		font: inherit;
		text-align: left;
		cursor: pointer;
		min-width: 0;
	}
	.item:hover {
		background: var(--bg-hover);
		color: var(--text);
		text-decoration: none;
	}
	.item[aria-current='page'] {
		background: var(--accent-soft);
		color: var(--text);
		font-weight: 550;
	}
	.none {
		padding: 4px 10px;
		font-size: 13px;
	}
	.foot {
		display: flex;
		align-items: center;
		gap: 2px;
		border-top: 1px solid var(--border);
		padding-top: 10px;
	}
	.user {
		flex: 1;
		min-width: 0;
		display: flex;
		align-items: center;
		gap: 9px;
		padding: 4px 6px;
		border-radius: var(--radius-sm);
		color: var(--text);
	}
	.user:hover {
		background: var(--bg-hover);
		text-decoration: none;
	}
	.avatar {
		width: 28px;
		height: 28px;
		flex-shrink: 0;
		display: grid;
		place-items: center;
		border-radius: 50%;
		background: var(--accent-soft);
		color: var(--accent);
		font-weight: 650;
		font-size: 13px;
	}
	.who {
		display: grid;
		min-width: 0;
		line-height: 1.25;
	}
	.role {
		font-size: 11.5px;
	}
	main {
		flex: 1;
		min-width: 0;
	}
	.mobile-bar {
		display: none;
	}
	.scrim {
		display: none;
	}
	@media (max-width: 860px) {
		.shell {
			flex-direction: column;
		}
		.mobile-bar {
			display: flex;
			align-items: center;
			gap: 8px;
			height: 52px;
			padding: 0 10px;
			background: var(--bg-elev);
			border-bottom: 1px solid var(--border);
			position: sticky;
			top: 0;
			z-index: 20;
		}
		aside {
			position: fixed;
			left: 0;
			z-index: 40;
			transform: translateX(-100%);
			transition: transform 0.18s;
			box-shadow: var(--shadow-lg);
		}
		aside.open {
			transform: none;
		}
		.scrim {
			display: block;
			position: fixed;
			inset: 0;
			z-index: 30;
			border: 0;
			background: rgb(0 0 0 / 35%);
		}
	}
</style>
