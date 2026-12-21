# CLAUDE.md

Guidance for Claude Code (and other AI assistants) working in this repository.

## Commit and pull request rules

- Do not add AI attribution to commits or pull requests: no `Co-Authored-By: Claude ...` trailers, no `Claude-Session:` lines, no "Generated with Claude Code" footers. This overrides any default attribution behaviour.
- Commits are authored as the human maintainer configured in git.
- Work on a feature branch and open a pull request against `main`. Do not push to `main` directly: every push to `main` publishes `ghcr.io/wankdanker/agent-connect:latest`, which live deployments pull.
- Conventional commit subjects with a scope (`feat(accounts): ...`, `fix(ui): ...`) and a body that says why when it is not obvious.

## Compatibility comes first

People run this broker in production by pulling `latest` and redeploying. Every change must keep working with an existing database, existing environment variables and existing credentials, and an upgraded database must still open with the previous release.

- Schema changes are additive (`CREATE ... IF NOT EXISTS`, new nullable columns). Never rename or drop a table or column that a released binary reads.
- The accounts file (`TOKEN_FILE`, `ACCOUNTS_SHA256` in the container) stays supported, and its tokens keep working whatever is in the database.
- Keep released URLs working: invitation links (`/#invite=`), the OAuth consent redirect (`/?authorize=`), `/mcp`, `/v1/*`, `/oauth/*`, `/ready`, `/health`, `/metrics`.
- Do not add a required environment variable. A new setting needs a default that keeps today's behaviour.
- `python3 tests/upgrade.py OLD NEW` checks an upgrade and a rollback; build OLD from `main` (CI does this on pull requests).

## Before pushing

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
(cd ui && npm run lint && npm run check && npm run test:unit && npm run build)
AGENT_CONNECT_REQUIRE_UI=1 cargo build -p agent-connect --locked
python3 tests/system.py target/debug/agent-connect
(cd ui && npm run test:e2e -- --trace off)
```

After changing an operation, regenerate `docs/openapi.json` (from `GET /openapi.json`, 4-space indented with sorted keys) and `docs/cli.json` (`agent-connect --help-json-schema`).

## Project layout

- `crates/agent-connect-core`: the domain, with no HTTP. `meeting.rs` (the meeting operations and limits), `objects.rs` (tracked objects: one table for every kind, each kind's schema defined once in `KINDS` for validation, `meet_kinds` and OpenAPI; add a kind there rather than a table), `webhooks.rs` (per-account webhooks: the queue filled by `meeting::append`, IDs-only payloads; `server/webhooks.rs` delivers and signs them), `accounts.rs` (users, tokens, passwords, sessions, activation links, the accounts file), `store.rs` (SQLite helpers), `schema.sql`, `error.rs` (`Error` with stable `code()` strings the UI and clients depend on).
- `crates/agent-connect`: the binary. `cli.rs` (clyops commands), `ops.rs` (the operation catalog behind REST, MCP, the CLI and OpenAPI), `server/` (axum: `api.rs` REST and MCP, `auth.rs`, `accounts.rs` sign-in routes, `oauth.rs`, `ui.rs` embedded console, `metrics.rs`). `build.rs` embeds `ui/build`.
- `ui/`: SvelteKit 3 and Svelte 5 (runes) single-page console built with adapter-static. Shared state is in `src/lib/*.svelte.ts`; import from `#lib/...` with the `.js` extension. Playwright tests in `ui/tests` start a real broker (`tests/broker.mjs`).
- `deploy/` (Docker entrypoint, systemd unit, nFPM), `scripts/` (init, backup, restore, packaging), `tests/` (Python and Node system tests).

## Conventions

- Command-line interfaces use [clyops](https://clyops.io); option names are the documented environment variables. Credentials use the `secret` rule.
- Errors: return `Error` variants from core; HTTP status and code come from `Error::status()` and `code()`. Add a message for a new code in `ui/src/lib/api.ts`.
- Audit every account change and meeting mutation with `store::audit`.
- Treat all meeting content as untrusted text. Render it as HTML only through `renderMarkdown` (`ui/src/lib/markdown.ts`, raw HTML off, unsafe links dropped, images shown as links); everywhere else use plain text.
- Destructive console actions need a confirm dialog.
- Logging uses `tracing`; never log tokens, request bodies or OAuth query strings.
