import { defineConfig, devices } from '@playwright/test';

// The suite drives a real broker: tests/broker.mjs starts the agent-connect binary (built with
// the UI embedded) on a fresh database and accounts file. Build both first:
//   npm run build && AGENT_CONNECT_REQUIRE_UI=1 cargo build -p agent-connect
const port = Number(process.env.E2E_PORT ?? 18923);

export default defineConfig({
	testDir: 'tests',
	fullyParallel: false,
	workers: 1,
	forbidOnly: !!process.env.CI,
	reporter: process.env.CI ? 'line' : 'list',
	timeout: 30_000,
	expect: { timeout: 7_000 },
	use: {
		baseURL: `http://127.0.0.1:${port}`,
		trace: 'off',
		...devices['Desktop Chrome'],
		viewport: { width: 1280, height: 820 }
	},
	webServer: {
		command: `node tests/broker.mjs ${port}`,
		url: `http://127.0.0.1:${port}/ready`,
		reuseExistingServer: false,
		stdout: 'pipe',
		stderr: 'pipe',
		timeout: 20_000
	}
});
