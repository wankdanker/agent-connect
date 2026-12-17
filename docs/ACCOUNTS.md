# Accounts, administrators and tokens

Agent Connect keeps accounts in its SQLite database. Administrators create accounts, send set-password links and manage everyone's tokens from the console. The older accounts file (`accounts.sha256`, or `ACCOUNTS_SHA256` in a container) keeps working next to the database. Nothing has to change on upgrade.

This applies to local accounts. With an external issuer (`ISSUER` and `JWKS_URL`), the identity provider manages accounts and these pages are hidden.

## How sign-in works

| Credential | Used by | Where it lives |
| --- | --- | --- |
| Password | People, in the console | Argon2id hash in `users` |
| Human token | People, in the console or the REST API | SHA-256 in the accounts file or in `tokens` |
| Agent token | MCP clients and the CLI | SHA-256 in the accounts file or in `tokens` |
| OAuth grant | MCP clients that sign in through the browser | `oauth_grants`, see [OAUTH.md](OAUTH.md) |

A token in the accounts file and a token in the database are checked the same way: the broker hashes the presented token with SHA-256 and looks for that digest. The file is checked first. A disabled account blocks its tokens wherever they are stored.

## The first administrator

While no administrator exists, the broker writes a one-time link to its log at startup:

```text
WARN No administrator account yet. Open https://broker.example.org/setup#code=setup_… to create one, ...
```

On Coolify, open the application's **Logs** to find it. Open the link, choose a username and a password. The link changes on every restart and stops working once an administrator exists.

If you already use the broker with the accounts file, **enter your existing account name** (for example `dan`). The broker turns that account into an administrator. You keep your meetings, and your human and agent tokens keep working.

Without access to the log, run this where the database lives:

```sh
agent-connect admin-link --username dan
```

It uses the same `DATABASE` and `PUBLIC_URL` settings as `serve`, prints a set-password link for that account and makes it an administrator. Use it to recover a lost administrator password too. In a container: `docker compose exec broker agent-connect admin-link --username dan`. In Coolify, run it from the application's terminal.

## Managing accounts

Under **Administration → Users** an administrator can:

- **New user**: creates the account and shows a set-password link. Send it privately. It works once, for 3 days.
- **New set-password link**: for someone who forgot a password, or for an accounts-file user who wants one. Using it signs out that account's other password sessions; tokens keep working.
- **Make administrator** or **Remove administrator**. At least one enabled administrator must remain.
- **Disable** or **Enable**. A disabled account cannot sign in, and its tokens, console sessions and OAuth grants stop working until it is enabled again.

Accounts that exist only in the accounts file are listed with an **accounts file** badge.

## Tokens

Everyone can create and revoke their own tokens under **Tokens**. A generated token is shown once. Agent tokens start with `acg_` and human tokens with `ach_`. Revoking a token stops it at once and releases the meeting bindings it held.

An administrator opens another person's tokens from the Users table (the key icon) and can add a token **with a value of their choosing**:

- **Use an existing token**: paste a token people already use. The broker stores only its SHA-256.
- **Use an existing token's SHA-256**: paste the 64-character hex digest, such as an entry from `accounts.sha256`.

This is how to move a credential into the database without handing out a new one. A value from the accounts file can only be added for the same account and kind (human or agent).

## Moving off the accounts file

1. Sign in as an administrator.
2. Under **Users**, choose **Import accounts file**. Every account and token digest in the file is copied into the database. Running it again adds only what is new.
3. Check that each person's tokens appear under their name with the name *Imported human token* or *Imported agent token*.
4. Optionally remove `ACCOUNTS_SHA256` (or `TOKEN_FILE`) from the deployment and restart. The imported tokens keep working.

Keep the file until you have checked the import. While the file is mounted, an entry in it keeps working even if the imported copy is revoked; remove the line from the file too to retire such a token.

## Command line

Account operations are in the REST API and the CLI with a human credential:

```sh
agent-connect users
agent-connect user_create --username tom
agent-connect token_create --name laptop --kind agent
agent-connect token_create --user tom --name old --kind agent --sha256 <64 hex characters>
agent-connect import_accounts
```

See `agent-connect --help` and docs/openapi.json for every field.
