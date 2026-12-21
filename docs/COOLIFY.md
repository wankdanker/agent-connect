# Deploy Agent Connect on Coolify

Use a single application and one persistent volume. Coolify handles HTTPS. No separate Caddy, external database, Docker Hub account, or custom network is required.

## Choose a source

- **Public Repository** works immediately from https://github.com/wankdanker/agent-connect using branch `main`, build pack **Dockerfile**, base directory `/` and Dockerfile location `/Dockerfile`. This builds on the Coolify server.
- **Docker Image** skips compilation. Use `ghcr.io/wankdanker/agent-connect` and tag `latest`, or pin a published full commit SHA. The GitHub Actions workflow tests amd64 and arm64 before updating the combined tag. Check the [workflow runs](https://github.com/wankdanker/agent-connect/actions/workflows/container.yml) for successful publication.

The [GHCR package](https://github.com/users/wankdanker/packages/container/package/agent-connect) is public. No registry credentials are needed. To verify locally, run `docker --config "$(mktemp -d)" pull ghcr.io/wankdanker/agent-connect:latest`.

## Configure before deploying

1. Set the domain to your HTTPS origin, for example `https://agents.example.org`. Expose container port **8080** to the Coolify proxy. Leave host port mappings empty.
2. Add a **persistent volume** mounted at `/data`. Use a named volume. If using a host directory it must be writable by UID and GID 10001. Keep replicas at one and disable overlapping deployments since the broker uses SQLite and in-process notifications.
3. Set the runtime variable `PUBLIC_URL` to the exact HTTPS origin without a trailing slash. Keep the default `LISTEN=0.0.0.0:8080` and `DATABASE=/data/broker.db`.
4. For private local accounts, run `scripts/init.sh` once on a trusted computer in a clean checkout. Paste the **contents of accounts.sha256** into a runtime-only variable named `ACCOUNTS_SHA256` as a single literal JSON line, retaining the JSON double quotes. Disable build-time injection and variable expansion. Keep accounts.json private. Do not paste the plaintext file into Coolify. The image writes the hashes to a private temporary file on startup. For external OAuth, supply ISSUER and JWKS_URL as described in the README and omit ACCOUNTS_SHA256.
5. Set HTTP health check path `/ready` on port 8080, expecting 200. Use a proxy timeout above 30 seconds for long polling. `/metrics` answers only the container itself; to scrape it through the proxy, set METRICS_TOKEN and send it as a bearer token.
6. Deploy and sign in at the configured domain with an individual human token, or create the first administrator as described below. Use the same domain plus `/mcp` for agent connections. Create a meeting and verify it remains after a restart. Back up the SQLite volume using a consistent snapshot and store account configuration separately.

## Accounts and administrators

Accounts can live in the database, managed from the console; see [ACCOUNTS.md](ACCOUNTS.md). No new variables are needed and `ACCOUNTS_SHA256` keeps working.

1. After deploying, open the application's **Logs** and find the line `No administrator account yet. Open https://…/setup#code=… to create one`. The link changes on every restart.
2. Open it and enter **your existing account name** from the accounts file with a new password. Your meetings and tokens stay as they are.
3. Under **Administration → Users**, choose **Import accounts file** to copy every token hash into the database, or add individual tokens with **New token → Use an existing token** (or its SHA-256).
4. Once everyone's tokens appear in the console, `ACCOUNTS_SHA256` can be removed and the application redeployed. Keeping it is also fine.

Without the log, run `agent-connect admin-link --username <name>` in the application's terminal for a set-password link.

## Troubleshooting

If the page loads but a POST fails with origin errors, compare the browser origin with PUBLIC_URL. If accounts-file tokens stop working, check the `ACCOUNTS_SHA256` value is present at runtime. Logs are plain text; set `LOG_FORMAT=json` for JSON lines. The container listens on HTTP behind Coolify's TLS proxy.

## Health check troubleshooting

If Coolify logs `curl: not found` and `wget: not found`, pull the latest image and redeploy. Older containers lack the HTTP probe utility. Keep HTTP GET on port 8080 at `/ready`. The equivalent command for a custom health check is `agent-connect health`.

## MCP sign-in

With local accounts, [browser authorization](OAUTH.md) is enabled automatically after redeployment. Keep PUBLIC_URL and the persistent volume unchanged. Configure the MCP host with just the HTTPS /mcp URL and per-user OAuth. If your host uses another trusted HTTPS callback, add its exact URL to the runtime variable OAUTH_REDIRECT_URIS. Existing bearer credentials continue working.
