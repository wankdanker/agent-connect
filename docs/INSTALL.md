# Native installs and release builds

The repository's `.gitlab-ci.yml` is for a GitLab checkout or mirror. GitHub Actions publishes the container separately. GitLab's console job builds SvelteKit once. The binary jobs embed that output, then the downloads job collects five archives, four Linux packages and checksums. Verify with `sha256sum -c SHA256SUMS` in the downloads directory. Use the per-platform .sha256 file if you downloaded only one platform's artifacts.

- Linux amd64 and arm64 use an amd64 Docker runner, Zig and nFPM. Each has a tarball, DEB and RPM. Use a recent glibc distribution (2.34 or newer for the packages).
- macOS amd64 (Intel) and arm64 (Apple Silicon) use GitLab's hosted macOS runner. This requires access to macOS runners. For a self-hosted Mac, replace the tag and remove the hosted image. Builds use ad hoc signing without Apple notarization.
- Windows amd64 uses MinGW from Linux and produces a ZIP. The server running on Windows can use a token hash file generated on another machine or via WSL.

## Install on Linux

Choose the file matching your architecture, replacing amd64 with arm64 as appropriate. Use one package manager.

```sh
sudo apt install ./agent-connect-0.1.0-linux-amd64.deb
# or
sudo dnf install ./agent-connect-0.1.0-linux-amd64.rpm
```

The packages install the executable, docs, bootstrap script and a systemd unit. No credentials are shipped. The service remains stopped until you initialize the accounts and opt in.

```sh
sudo install -d -m 755 /etc/agent-connect
sudo sh -c 'cd /etc/agent-connect && /usr/share/agent-connect/init.sh'   # optional: accounts file
sudo systemctl daemon-reload
sudo systemctl enable --now agent-connect
curl --fail http://localhost:8080/ready
```

Without init.sh, create the first administrator from the setup link in `journalctl -u agent-connect` (see [ACCOUNTS.md](ACCOUNTS.md)). Keep /etc/agent-connect/accounts.json root-only. Distribute tokens separately. Use /etc/agent-connect/broker.env for overrides such as PUBLIC_URL. State lives under /var/lib/agent-connect. Stop and disable the service before uninstalling. Retain the database and credentials until you are sure they are no longer needed.

## Portable archives

Extract the archive and run `./agent-connect --help`. To host locally, run `./agent-connect serve` and open the setup link it logs, or run `./init.sh` first for an accounts file. On Windows use `agent-connect.exe` and set TOKEN_FILE to the generated accounts.sha256 file. For CLI-only use, set CONNECT_TOKEN and CONNECT_URL. No UI directory or Node runtime is needed.

To build the same executable locally, run `npm ci && npm run build` in ui/, then `cargo build --locked --release -p agent-connect` in the repository root. The build embeds ui/build when it exists; set `AGENT_CONNECT_REQUIRE_UI=1` to fail instead of building without the console. Build only from a clean, trusted ui/build directory.
