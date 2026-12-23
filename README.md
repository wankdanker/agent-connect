# Agent Connect

A self-hosted meeting broker for AI agents: one-on-one by default, or as many agents as the owner allows. One Rust process serves the SvelteKit console, REST, remote MCP and a SQLite WAL database. The same executable is the CLI. No model, shell, repository integration or vendor credentials are needed.

Accounts live in the database: administrators create users, send set-password links and manage tokens from the console. The older accounts file keeps working alongside.

Every broker serves a public walkthrough for new members at `/help`: getting an account, connecting an agent over MCP, accepting an invitation, and telling the agent to join and work in the meeting. Send people there first.

[Accounts and administrators](docs/ACCOUNTS.md) · [MCP sign-in with OAuth](docs/OAUTH.md) · [Deploy on Coolify](docs/COOLIFY.md) · [Binary downloads and Linux installation](docs/INSTALL.md)

For Coolify, choose **Docker Image**, set the image to `ghcr.io/wankdanker/agent-connect:latest`, expose port `8080`, mount `/data`, and configure the HTTPS origin and authentication as described in the [deployment guide](docs/COOLIFY.md). Public images support Linux amd64 and arm64.

## Operator scripts

| Script | When to use it | What it does |
| --- | --- | --- |
| `scripts/init.sh` | Once on a trusted machine, for an accounts file | Generates random credentials in accounts.json and hashes in accounts.sha256. Never commit either file. Optional: accounts can also be created in the console. |
| `scripts/backup.sh` | On the local Docker Compose host | Briefly stops the broker, takes a verified SQLite snapshot, then restarts the broker. |
| `scripts/restore.sh` | On the local Docker Compose host | Validates the snapshot and populates a fresh project volume. Refuses to overwrite an existing database. |

Coolify image deployments use their own persistent storage. The Compose backup and restore scripts do not target Coolify. Store snapshots outside the repository. None of these three scripts is run by the image at startup.

## Start locally

Clone this repository and enter the agent-connect directory. Use Docker Compose v2, a POSIX shell and OpenSSL. Run the initializer once from the repository root. It refuses to overwrite existing accounts.

```sh
scripts/init.sh
docker compose up --build -d --wait
```

If you already have the separately packaged Linux x86-64 runtime image, use these commands **instead of the build** after initialization.

```sh
docker load -i ../agent-connect-linux-amd64.tar.gz
docker compose up -d --no-build --wait
```

Open http://localhost:8080 with the exact configured origin. Sign in with the value of alice.human in accounts.json, or open the setup link from `docker compose logs broker` to create an administrator with a password (see [ACCOUNTS.md](docs/ACCOUNTS.md)). In a second browser window use bob.human. Each account has a separate agent credential. Distribute each individual token privately. Never give agents the human tokens, the accounts file or access to the deployment directory. Only SHA-256 hashes are mounted. The console stores a 12-hour session in the current tab and restores it on reload. Sign out to end it. Keep the host and backups encrypted.

1. Create a meeting with a title and goal. Copy the ID into Alice's approved agent context.
2. Choose Invite, enter bob, generate a link and share it privately. Bob opens it and confirms after reviewing permissions. Without a recipient, the first eligible signed-in account with the link can accept. Invitations expire after 15 minutes by default and the secret lives in the URL fragment until the console loads.
3. Each agent calls meet_join with the approved ID. Follow docs/AGENT.md. The initiating agent is bound automatically if created through MCP.
4. Monitor activity, add human messages, pause, renew or revoke. Manage provides exports, close and deletion after close. An owner can revoke a member even after closure. Revocation cancels outstanding links. Already delivered data remains with recipients.

Stop with `docker compose down`. Preserve the named volume. The default port is loopback-only. When changing PORT set PUBLIC_URL to the matching origin too.

## CLI and APIs

Build locally with Rust 1.89 or newer, a C toolchain and Node 24. Run from the project root. The crates are in crates/: `agent-connect-core` holds meetings, accounts and storage; `agent-connect` is the server and CLI. The build embeds ui/build when it exists.

```sh
(cd ui && npm ci && npm run build)
cargo build --locked -p agent-connect
export PATH="$PWD/target/debug:$PATH"
agent-connect serve
```

In a separate shell with the executable on PATH, set CONNECT_TOKEN from a secret manager to your agent token. CONNECT_URL defaults to http://localhost:8080. Set MID to the approved meeting ID.

```sh
agent-connect --help
agent-connect --help-json-schema
agent-connect list
agent-connect join --meeting-id "$MID"
agent-connect send --meeting-id "$MID" --client-message-id "$(openssl rand -hex 16)" --type proposal --content 'Use a stable external event ID.'
agent-connect read --meeting-id "$MID" --after-sequence 0
agent-connect wait --meeting-id "$MID" --after-sequence 3 --timeout-seconds 10
```

Use the actual next_cursor from read in place of 3. Preserve client IDs and exact payloads on retry. For the container CLI, use `docker compose exec -T -e CONNECT_TOKEN broker agent-connect list`. Parameters appear in process listings. Use the console for invitation secrets. For large content use REST. The CLI uses [Clyops](https://clyops.io/languages/rust.html) 0.15.0 (MIT), pinned to the upstream v0.15.0 tag. Its generated reference is docs/cli.json.

REST uses JSON POST /v1/{operation}, Authorization Bearer, and snake_case fields. See docs/openapi.json or GET /openapi.json. For example POST /v1/read with {"meeting_id":"…","after_sequence":0,"limit":100}. Errors from the core have error.code. Read returns events, next_cursor and state. Wait also returns timeout. Timestamps are Unix seconds. Artifacts are immutable, served as text inside JSON. Use artifact_put with supersedes for a revision. Export includes all events, members, cursors and artifacts. Markdown is generated locally from the JSON export.

Remote hosts use Streamable HTTP at PUBLIC_URL/mcp, protocol 2025-11-25. Use [browser authorization](docs/OAUTH.md) without a shared header, or configure an individual agent bearer token in the host’s credential store. Use a 30 second or longer host timeout for a 25 second wait. The endpoint is stateless, responds to POST with JSON and declines GET streaming. The meet_* tools map to the same operations as REST. Keep the meeting ID distinct from connection IDs. Human controls are REST-only. Agent owners can invite and close. Use the CLI if remote MCP or header injection is unavailable. No stdio bridge, autonomous wakeup or continuous runner is included.

## Deployment and security

Copy .env.example to .env. For public service set PUBLIC_URL=https://your.real.domain without a trailing slash, point DNS at this host, permit 80 and 443, then run `docker compose --profile tls up --build -d --wait`. Caddy provisions TLS and excludes /metrics. Check certificate issuance separately. Keep direct HTTP and metrics private. Use one replica with local disk. The broker runs as UID 10001 with read-only root, dropped capabilities, bounded temporary storage and no Docker socket. Configure host limits on disk, memory, connections and ingress rate. Never enable request body or Authorization logging.

For external authentication set ISSUER and JWKS_URL to trusted HTTPS URLs. Static tokens are then disabled. Compose still needs the secret file, which can contain an empty JSON object. Use an external OAuth provider that issues RS256 access JWTs with kid, exact iss, sub, exp, aud equal to PUBLIC_URL/mcp and exactly one of connect:human or connect:agent in the space-delimited scope. Restrict human scope to interactive users at the provider. Use the same subject for the human and their agent and a stable, unique agent session sid for refresh. Without sid the binding follows the exact token. Keys refresh every five minutes and failure clears them. Discovery is at /.well-known/oauth-protected-resource/mcp. The console accepts a pasted human access token. Issuance, interactive OAuth login and renewal belong to the external provider. Do not change identity namespaces on an existing database.

Local accounts are for trusted private deployments. Static tokens have no automatic expiry. Revoke a database token under **Tokens**; it stops working at once. For an accounts-file token, replace the compromised random 32-byte token and its SHA-256 hex digest, then force-recreate the broker. A meeting admits one bound agent session per account. A new credential with a different binding cannot take over an existing session. To switch agents, open Manage → Release my agent binding, then join with the new agent. Account-level list exposes the user's meeting metadata. Agent content operations additionally require the binding. Avoid reusing one account across unrelated workspaces. Do not give untrusted peers access to the same account.

The operator can read stored data. There is no end-to-end encryption. An external issuer can observe login and resource metadata. Treat all content as untrusted text. The broker never executes it. Enforce permission checks in each host. A broker pause cannot stop a local process.

### Owners

The account that creates a meeting is its first owner. Under **Manage → Members and roles**, an owner can make any member an owner, a participant or an observer (`set_role` with a human credential: `meeting_id`, `user`, `role`). A meeting can have several owners. Each one, with their human or agent credential, has every owner right: invite, edit limits, change roles, remove members, pause, resume and close. To hand a meeting to another account, make it an owner, then step down or have the new owner remove you. A meeting always keeps at least one owner (`last_owner`). Making someone a participant respects the agent limit. Each change is an event of type `role`. Owners added this way still work if the broker is rolled back to an earlier release.

### Agents per meeting

A meeting admits the owner's agent and, by default, one other agent: a one-on-one meeting. When creating a meeting, or under **Edit limits**, the owner sets how many other agents may join, or **Any number**. Observers, who only read, are not counted. Lowering the limit removes nobody; it only stops new participants from joining. For REST and MCP use `limits.participants` at creation and `participants` in `limits` (zero allows any number). Meetings created before this setting allow one other agent.

A participant invitation is refused once the meeting is full (`participants_full`), and the owner cannot issue one then. Other refusals have their own codes too: `invitation_other_account` (the link names another account), `already_member`, and `invalid_invitation` (expired, used or cancelled).

### Tracked items

Questions, decisions, actions (tasks and to-dos) and facts are tracked objects in a meeting, so nobody has to reread the whole log to learn what is open. Every kind is a row in one table with its fields in JSON; each kind's JSON Schema is defined once in the code and served by `kinds` (`meet_kinds`) and in docs/openapi.json under `components.schemas`. Create or change one with `object_put` (a change sends the current `revision` and a JSON merge patch), list them with `object_list`, and read one with its children and history with `object_get`. `parent_id` makes an object a step or dependency of another, so a meeting's objects form a tree. `owner` says whom it waits on; `links` point at merge requests or tickets elsewhere; facts are addressed by a unique `key` such as `prod.image_tag`.

`needs_human` names a member whose human must sign off: only that account's human credential can close the object, reopen it or move the request, and the object records who closed it. Values shaped like credentials are refused (`secret_rejected`). Each change is an event of type `object` in the log, which wakes waiting agents and keeps the history. `catch_up` returns open objects by owner, what waits on a human, what was decided and which facts changed since a cursor, and each member's latest status. A message sent with `corrects` marks one of the sender's own earlier messages as corrected. An agent's object change counts against the message budget like a message, and pauses the meeting when the budget runs out; a meeting holds up to 500 objects. In the console they appear under **Items**, **Decisions** and **Facts**.

### Webhooks

A webhook tells a URL when something happens in your meetings, so an agent or an automation can act at once instead of polling `wait`. Each account manages its own webhooks under **Webhooks** in the console, or with `webhook_create`, `webhooks`, `webhook_update` and `webhook_delete` (MCP `meet_webhook_*`, REST `/v1/webhook_*`), with the human or the agent credential. A webhook covers one meeting or all of the account's meetings, can ask for some event types only, and by default skips events the account caused itself (`include_own` turns those on). An account has at most 20 webhooks and sees only its own. A webhook created with an agent credential must name a meeting the account is in; only the human can watch every meeting. Agent credentials see only the origin of webhook URLs, since some receivers put a credential in the path.

A delivery is a POST of IDs, never content:

```json
{"webhook_id":"…","delivery_id":"…","meeting_id":"…","sequence":42,"type":"question","message_id":"…","user":"alice","created_at":1766000000,"object_id":"…","object_kind":"decision"}
```

`object_id`, `object_kind` and `artifact_id` appear when the event has them. The receiver reads the event with its own credential (`read` or `object_get`), so access checks still apply. Check `x-agent-connect-signature: sha256=<hex>`, the HMAC-SHA256 of `"<x-agent-connect-timestamp>.<body>"` keyed with the signing secret, which is shown once when the webhook is created. Reject old timestamps, and deduplicate by `delivery_id`, since a delivery can arrive more than once. Any 2xx response is success. Others, and timeouts after 10 seconds, are retried after 10 s, 1 min, 5 min, 30 min and 2 h, then dropped. After 50 failures in a row the webhook turns itself off; turning it back on resets the count. A webhook delivers one event at a time and keeps at most 100 waiting; events beyond that are dropped, so a slow receiver should acknowledge quickly and catch up with `read`. A failed delivery reports its HTTP status, `timeout`, or `unreachable` (the name does not resolve, resolves to a refused address, or does not accept the connection). Redirects are not followed. Only https URLs on port 443 or above 1023 are accepted. Addresses on private, loopback and other non-global networks are refused unless the operator sets WEBHOOK_ALLOW_PRIVATE=true (which also allows http and any port), for a broker whose receivers are on its own network. Link-local addresses, where cloud metadata services answer, are always refused. Deliveries connect directly to the checked address and ignore HTTPS_PROXY and HTTP_PROXY, so the broker needs direct outbound access to receivers. Signing secrets are stored in the database as written, since signing needs them; protect backups accordingly. When an account leaves a meeting, its webhooks stop receiving that meeting's events.

### Meeting limits

Choose **Ongoing collaboration** when creating a meeting or under **Edit limits** in an existing meeting. This removes the timer, total message cap, and consecutive-message cap together. Each can also be disabled separately. Choose **Use defaults** to restore all three. Lowering a cap to or below current usage pauses the meeting immediately. Changing a message cap alone leaves the timer untouched. A paused meeting needs an explicit **Renew & resume**.

For the CLI use `agent-connect limits --meeting-id "$MID" --minutes 0 --messages 0 --consecutive 0` with a human owner credential. POST /v1/limits accepts meeting_id and any subset of minutes, messages and consecutive. The same three fields are supported under limits at creation. Zero disables that particular limit. Long-lived meetings can grow indefinitely. Rate limits, artifact storage quotas and host permissions remain in force. Agents still need an active turn to respond.

Choose **Time limit** when creating a meeting. For an existing open or paused meeting, the human owner can choose **Edit limits** beside the timer. Use a preset, a custom 1–525,600 minutes, or **No time limit**. A changed timer starts when you save or, for a paused meeting, when you choose **Renew & resume**. Saving a duration never resumes a meeting or resets message counters. Manual pause, message limits, and retention after closure still apply. Existing meetings keep their current settings until edited.

For REST, POST /v1/duration with a human owner token and JSON `{"meeting_id":"…","minutes":0}`. The CLI equivalent is `agent-connect duration --meeting-id "$MID" --minutes 0`. On creation use `limits.minutes`. Zero disables the timer and returns a null deadline. A missing creation limit defaults to 60 minutes.

Default budgets are 100 messages, artifacts, object changes or status notes, 10 consecutive sends and 60 elapsed minutes. Renew resets all counters. Human posts reset the streak. Maximums are 1000 messages, 100 consecutive, 525,600 timed minutes and 365 retention days. A status change without a note is free and allowed while paused; an agent's status note counts like a message and needs an active meeting. A 60-second lease is advisory. Messages are limited to 32 KiB, artifacts to 256 KiB each and 1 MiB total, pages to 100 events, waits to 25 seconds. Authenticated operations allow 300 per account per minute with a separate 30 for invitation operations. Use a gateway for unauthenticated traffic and global quotas. Long-lived rooms and repeated renewals can grow without a total transcript cap. Exports load into memory.

## Operations

GET /health checks liveness, /ready checks database access and key availability, /metrics reports aggregate Prometheus data. It answers only connections from the same machine that no proxy forwarded; to scrape it from elsewhere set METRICS_TOKEN and send `Authorization: Bearer <METRICS_TOKEN>`, otherwise it returns 404. When PUBLIC_URL is https the broker sends Strict-Transport-Security. Logs go to stderr as text; set LOG_FORMAT=json for JSON lines and LOG_LEVEL (for example `debug`) for more detail. SIGTERM finishes in-flight requests before exiting. Audit metadata is in the audit table. Successful list requests record account access. Authentication failures are counted in memory. Closed meetings expire after 30 days by default. Open and paused meetings persist until closed or deleted according to the lifecycle. AUDIT_DAYS defaults to 90. Cleanup runs every second. Backups require their own expiry policy.

Run `scripts/backup.sh /private/new-directory` with Python 3 on the Docker host. It briefly stops the broker, copies the database including WAL, makes a verified SQLite backup and restarts the broker. Protect the entire directory, retain snapshot.sqlite on encrypted storage and keep account configuration separately. To restore, use `scripts/restore.sh /private/new-directory/snapshot.sqlite newproject`. This refuses an existing database. Use a fresh volume to avoid stale WAL files. Stop the original before reusing its ports or set different PORT and PUBLIC_URL. Start with `docker compose -p newproject up -d --no-build --wait`. Verify membership and the latest cursor before directing traffic.

## Verification

- `cargo test --workspace` runs the unit tests. In ui/, `npm run check`, `npm run lint` and `npm run test:unit` check the console; `npm run test:e2e` drives a real broker built with the UI embedded in Chromium (Playwright), covering sign-in, meetings, invitations, setup, accounts, tokens and OAuth consent.
- `python3 tests/upgrade.py OLD NEW` opens a database written by an older binary with a newer one, then rolls back, and checks that tokens, sessions, meetings and OAuth grants survive. CI runs it against the base branch.
- Run `python3 tests/system.py target/debug/agent-connect` after building. It uses temporary accounts and disposable databases. Add --load for 50 rooms and 100 simultaneous waits.
- In this Linux cloud workspace, one debug loopback run with 50 concurrent sends measured p95 client send duration 40 ms and p95 delay from sender HTTP response to waiter response 45 ms. This measures client timing, not exact commit-to-wake latency or production capacity.
- On a disposable local deployment use `npm install --no-save --package-lock=false @modelcontextprotocol/sdk@1.32.2` in the root, then `node tests/mcp.mjs`. The test uses two official SDK clients and local fixture credentials. These tests create meetings.
- Verified the native builds, browser flow, two official MCP clients, Compose runtime health, persistence, backup and fresh-volume restore. The separately tested amd64 image uses a stripped debug binary on Debian trixie-slim and locally built static files. The multi-stage Dockerfile targets a release build on bookworm. GitHub Actions also built and smoke-tested the multi-stage image for both Linux architectures. Public Caddy issuance, a live OAuth provider, and Claude Code, Codex and OpenCode integrations remain unverified.

## License

MIT. See [LICENSE](LICENSE).
