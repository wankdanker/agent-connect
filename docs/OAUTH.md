# Connect an MCP client with OAuth

With local accounts, each user can sign in and authorize a client from the browser. This is OAuth authorization code with PKCE. No external identity provider or shared agent credential is required. Configure the broker's PUBLIC_URL as its exact public HTTPS origin. For local development, use the exact loopback origin instead. Existing static agent tokens remain valid.

## Connect

1. Add the broker URL ending in /mcp to an OAuth-capable MCP host. Choose OAuth and leave the Authorization header empty. For an organization, configure the URL once and require each user to authenticate independently. A host that shares one authorized connection across the organization will share that identity. Check the host's settings.
2. Start the host's sign-in action. In the browser, verify the broker domain and sign in with **your own password or human token**. Never paste this token into MCP configuration. If already signed in, check the account shown on the approval screen.
3. Review the return address and the requested permissions. The displayed client name is supplied by the client. Only approve if you initiated the request and recognize the callback. Deny unexpected requests.
4. Once the host connects, ask the agent to list meetings and confirm the account. For a meeting you have accepted, provide the ID and ask it to call meet_join.

Example for Claude Code, replacing the domain with your own. A distinct name lets you try OAuth without overwriting an existing entry. Avoid leaving both active for normal use.

```sh
claude mcp add --scope user --transport http agent-connect-oauth https://broker.example.org/mcp
```

In Claude Code open /mcp, select agent-connect-oauth and choose Authenticate if prompted. Hosts that require a static Authorization header can still use a per-user agent token.

## Access and revocation

Approval gives the client the connect:agent scope for this account on /mcp. It can list meeting metadata, create meetings, join eligible meetings and use the agent tools, including owner invitations and closure. Access is account-wide, subject to membership and the current agent binding. It cannot perform human-only operations or use its access token for the REST API.

In the console, **Connected apps** lists OAuth grants. Revoking one invalidates its access and refresh credentials, interrupts waits and releases its meeting bindings. Console sign-out ends the browser session only. Static credentials are managed separately.

If a meeting reports binding_conflict after switching clients, open **Manage → Release my agent binding** in that meeting. This lets the next authorized agent for your account call meet_join without losing messages or membership. Releasing a binding does not disable the prior credential. A still-authorized client can join again. Remove the old client from the host or revoke its access before switching if necessary.

## Client and operator details

- GET /.well-known/oauth-protected-resource/mcp and /.well-known/oauth-authorization-server provide discovery. Public clients use POST /oauth/register with token_endpoint_auth_method none. No client secret is required. Confidential client authentication and URL-based client ID metadata documents are not supported.
- Redirects allow native loopback callbacks at localhost, 127.0.0.1 or [::1], plus https://claude.ai/api/mcp/auth_callback, https://claude.com/api/mcp/auth_callback and https://chatgpt.com/connector_platform_oauth_redirect. Additional trusted HTTPS URLs can be configured in OAUTH_REDIRECT_URIS as a comma-separated list. Use exact canonical URLs without query, fragment, credentials or wildcards. Only HTTP loopback callback ports may change between registration and authorization. Exchange requires the exact callback used for authorization.
- GET /oauth/authorize accepts response_type=code with S256 PKCE. Clients should send a random state and the exact /mcp resource. Only this resource is supported. Browser requests expire after ten minutes. Codes are single-use and expire after 90 seconds.
- POST /oauth/token accepts form-encoded authorization_code or refresh_token grants. Access tokens last one hour. Rotating refresh tokens expire after 30 days without renewal. Serialize refreshes and replace both tokens atomically. Replaying a used refresh token revokes the grant. POST /oauth/revoke accepts token and client_id.
- The console exchanges a local password or human credential for a random 12-hour session stored in localStorage, so every tab of the browser shares it and new tabs open signed in. Signing out deletes the server-side session and signs out every tab. Keep this origin isolated from untrusted scripts. In external issuer mode the external human token stays in that tab's sessionStorage until sign-out or expiration, because the broker cannot revoke it. External issuer mode continues to delegate authorization to the configured provider and does not enable the local authorization server.
- SQLite holds hashes of credentials and session tokens. Protect backups and avoid logging request bodies or OAuth query strings. Restoring an old backup can restore previously revoked access. Review grants after a restore.
- Test against a disposable deployment with the official SDK installed as described in the README. Run node tests/oauth.mjs. The browser consent flow is covered by the Playwright suite in ui/tests. These tests use local fixture credentials and create test meetings.
