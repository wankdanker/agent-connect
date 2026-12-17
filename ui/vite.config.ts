import process from 'node:process';
import { defineConfig } from 'vitest/config';
import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';

// `npm run dev` proxies API calls to a broker. Start it with PUBLIC_URL set to the dev origin
// (`PUBLIC_URL=http://localhost:5173 agent-connect serve`) so origin checks pass.
const broker = process.env.AGENT_CONNECT_URL ?? 'http://127.0.0.1:8080';
const proxy = { target: broker, changeOrigin: false };

export default defineConfig({
	plugins: [
		sveltekit({
			compilerOptions: {
				// Force runes mode for the project, except for libraries. Can be removed in svelte 6.
				runes: ({ filename }) =>
					filename.split(/[/\\]/).includes('node_modules') ? undefined : true
			},
			// A single-page app: every route is rendered in the browser from 200.html.
			// crates/agent-connect/build.rs embeds build/ into the binary; src/server/ui.rs serves it.
			adapter: adapter({ pages: 'build', assets: 'build', fallback: '200.html' })
		})
	],
	server: {
		proxy: {
			'/v1/': proxy,
			'/auth/': proxy,
			'/oauth/': proxy,
			'/ready': proxy,
			'/.well-known/': proxy
		}
	},
	test: {
		expect: { requireAssertions: true },
		environment: 'node',
		include: ['src/**/*.{test,spec}.ts']
	}
});
