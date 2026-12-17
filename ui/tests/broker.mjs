// Start a disposable broker for the e2e suite: a temp directory holding the database, an
// accounts file for alice and bob (the legacy SHA-256 format) and the server log, which
// carries the one-time setup link.
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { createWriteStream, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { TOKENS } from './tokens.js';

const port = process.argv[2] ?? '18923';
const bin = resolve(process.env.AGENT_CONNECT_BIN ?? '../target/debug/agent-connect');
const dir = mkdtempSync(join(tmpdir(), 'agent-connect-e2e-'));
/** @param {string} s */
const sha = (s) => createHash('sha256').update(s).digest('hex');
const accounts = Object.fromEntries(
	Object.entries(TOKENS).map(([user, t]) => [user, { human: sha(t.human), agent: sha(t.agent) }])
);
writeFileSync(join(dir, 'accounts.sha256'), JSON.stringify(accounts));
writeFileSync(join(tmpdir(), 'agent-connect-e2e.dir'), dir);

const log = createWriteStream(join(dir, 'server.log'));
const origin = `http://127.0.0.1:${port}`;
const child = spawn(bin, ['serve'], {
	cwd: dir,
	env: {
		...process.env,
		ISSUER: '',
		DATABASE: join(dir, 'broker.db'),
		LISTEN: `127.0.0.1:${port}`,
		PUBLIC_URL: origin,
		TOKEN_FILE: join(dir, 'accounts.sha256'),
		OAUTH_REDIRECT_URIS: 'http://127.0.0.1:19991/callback'
	},
	stdio: ['ignore', 'pipe', 'pipe']
});
for (const s of [child.stdout, child.stderr]) {
	s.pipe(log);
	s.pipe(process.stderr);
}
child.on('exit', (code) => process.exit(code ?? 0));
for (const sig of ['SIGINT', 'SIGTERM']) process.on(sig, () => child.kill('SIGTERM'));
