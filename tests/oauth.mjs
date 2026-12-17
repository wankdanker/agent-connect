// Run against a disposable broker with ./init.sh credentials and the official MCP SDK.
import { auth } from "@modelcontextprotocol/sdk/client/auth.js";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StreamableHTTPClientTransport } from "@modelcontextprotocol/sdk/client/streamableHttp.js";
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
const base = "http://localhost:" + (process.env.PORT || 8080);
const serverUrl = base + "/mcp";
const accounts = JSON.parse(readFileSync("accounts.json"));
const redirect = "http://127.0.0.1:19991/callback";
const provider = {
  redirectUrl: redirect,
  clientMetadata: {
    client_name: "Test SDK",
    redirect_uris: ["http://127.0.0.1:19992/callback"],
    token_endpoint_auth_method: "none",
    grant_types: ["authorization_code", "refresh_token"],
  },
  state() {
    return "test-state";
  },
  clientInformation() {
    return this.client;
  },
  saveClientInformation(value) {
    this.client = value;
  },
  redirectToAuthorization(value) {
    this.url = value;
  },
  tokens() {
    return this.saved;
  },
  saveTokens(value) {
    this.saved = value;
  },
  saveCodeVerifier(value) {
    this.verifier = value;
  },
  codeVerifier() {
    return this.verifier;
  },
};
async function post(path, body, token, status = 200) {
  const r = await fetch(base + path, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      Authorization: "Bearer " + token,
    },
    body: JSON.stringify(body),
  });
  assert.equal(r.status, status, path);
  return r.json();
}
async function token(body, status) {
  const r = await fetch(base + "/oauth/token", {
    method: "POST",
    body: new URLSearchParams({
      client_id: provider.client.client_id,
      resource: serverUrl,
      ...body,
    }),
  });
  assert.equal(r.status, status);
  return r.json();
}
async function approve(user, allow) {
  assert.equal(await auth(provider, { serverUrl }), "REDIRECT");
  const res = await fetch(provider.url, { redirect: "manual" });
  assert.equal(res.status, 303);
  const request = new URL(res.headers.get("location")).searchParams.get(
    "authorize",
  );
  const data = { request, approve: allow };
  await post("/oauth/consent", data, accounts[user].agent, 403);
  const review = await post(
    "/oauth/consent",
    { request },
    accounts[user].human,
  );
  assert.equal(review.user, user);
  assert.equal(review.redirect, redirect);
  const { location } = await post("/oauth/consent", data, accounts[user].human);
  await post("/oauth/consent", data, accounts[user].human, 400);
  const callback = new URL(location);
  assert.equal(callback.searchParams.get("state"), "test-state");
  if (!allow) {
    assert.equal(callback.searchParams.get("error"), "access_denied");
    assert(!callback.searchParams.has("code"));
    return;
  }
  const code = callback.searchParams.get("code");
  const form = {
    grant_type: "authorization_code",
    code,
    redirect_uri: redirect,
    code_verifier: provider.verifier,
  };
  await token({ ...form, code_verifier: "w".repeat(43) }, 400);
  await token({ ...form, resource: base + "/wrong" }, 400);
  await token({ ...form, redirect_uri: redirect + "2" }, 400);
  await token({ ...form, client_id: "invalid" }, 400);
  assert.equal(
    await auth(provider, { serverUrl, authorizationCode: code }),
    "AUTHORIZED",
  );
  await token(form, 400);
}
await post(
  "/oauth/register",
  { redirect_uris: ["https://example.invalid/callback"] },
  "",
  400,
);
await approve("alice", false);
await approve("alice", true);
const original = provider.saved;
const client = new Client({ name: "test", version: "1" });
await client.connect(
  new StreamableHTTPClientTransport(new URL(serverUrl), {
    authProvider: provider,
  }),
);
const created = await client.callTool({
  name: "meet_create",
  arguments: { title: "OAuth", goal: "Verify the binding" },
});
assert.equal(created.structuredContent.owner, "alice");
const meeting_id = created.structuredContent.meeting_id;
await client.close();
const rpc = (access, name, args, status = 200) =>
  post(
    "/mcp",
    {
      jsonrpc: "2.0",
      id: 2,
      method: "tools/call",
      params: { name: "meet_" + name, arguments: args },
    },
    access,
    status,
  );
const refresh = {
  grant_type: "refresh_token",
  refresh_token: original.refresh_token,
};
const rotated = await token(refresh, 200);
await rpc(original.access_token, "list", {}, 401);
await post("/v1/list", {}, rotated.access_token, 403);
const r = await rpc(rotated.access_token, "status", { meeting_id });
assert.equal(r.result.structuredContent.owner, "alice");
await token(refresh, 400);
await rpc(rotated.access_token, "list", {}, 401);
provider.saved = undefined;
await approve("bob", true);
assert.equal(
  (await rpc(provider.saved.access_token, "list", {})).result.structuredContent
    .user,
  "bob",
);
const existing = await post(
  "/v1/create",
  { title: "Existing room", goal: "Reconnect" },
  accounts.bob.agent,
);
const ref = { meeting_id: existing.meeting_id };
const userToken = provider.saved.access_token;
assert.equal(
  (await rpc(userToken, "join", ref)).result.structuredContent.error.code,
  "binding_conflict",
);
await post("/oauth/disconnect", ref, accounts.alice.human, 404);
await post("/oauth/disconnect", ref, accounts.bob.human);
assert.equal(
  (await rpc(userToken, "join", ref)).result.structuredContent.meeting
    .meeting_id,
  existing.meeting_id,
);
await post("/v1/read", { ...ref, after_sequence: 0 }, accounts.bob.agent, 403);
const waiting = rpc(
  userToken,
  "wait",
  { ...ref, after_sequence: existing.sequence, timeout_seconds: 5 },
  401,
);
await new Promise((resolve) => setTimeout(resolve, 200));
const grant = (await post("/oauth/grants", {}, accounts.bob.human)).grants.find(
  (g) => g.name === "Test SDK",
);
assert(grant);
await post("/oauth/grants", { revoke: grant.id }, accounts.alice.human, 404);
await post("/oauth/grants", { revoke: grant.id }, accounts.bob.human);
await waiting;
await rpc(provider.saved.access_token, "list", {}, 401);
assert.equal(
  (await post("/v1/join", ref, accounts.bob.agent)).meeting.meeting_id,
  existing.meeting_id,
);
await token(
  { grant_type: "refresh_token", refresh_token: provider.saved.refresh_token },
  400,
);
console.log(
  "MCP SDK discovery, registration, PKCE, denial, approval, isolation, rotation and revocation passed",
);
