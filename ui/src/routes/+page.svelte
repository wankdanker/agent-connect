<script>
  import { onMount } from "svelte";
  import {
    Cable,
    ArrowRight,
    KeyRound,
    Eye,
    EyeOff,
    BookOpen,
    ShieldCheck,
    Plus,
    LogOut,
    Copy,
    Send,
    Pause,
    Play,
    Download,
    UserPlus,
    X,
    FileText,
    MessagesSquare,
    ChevronDown,
    Square,
    Trash2,
  } from "@lucide/svelte";
  import "./style.css";
  import Limits from "./Limits.svelte";
  const sessionKey = "agent-connect.console";
  let local = false,
    authorization = "",
    approval = null,
    clients = [],
    restoring = false;
  let token = "",
    secret = "",
    visible = false,
    user = "",
    rooms = [],
    room = null,
    events = [],
    selected = "",
    error = "",
    modal = "",
    title = "",
    goal = "",
    recipient = "",
    url = "",
    draft = "",
    artifact,
    invitation,
    role = "participant",
    tab = "Activity",
    dialog,
    connected = false,
    minutes = 60,
    editMinutes = 60,
    editMessages = 100,
    editConsecutive = 10,
    editingId = "",
    messages = 100,
    retention = 30,
    consecutive = 10,
    busy = false;
  $: owner = room?.owner === user;
  $: observer = room?.members.find((p) => p.user === user)?.role === "observer";
  $: closed = room?.state === "CLOSED";
  onMount(() => {
    authorization = new URL(location.href).searchParams.get("authorize") || "";
    secret = authorization
      ? ""
      : new URLSearchParams(location.hash.slice(1)).get("invite") || "";
    if (secret) history.replaceState(null, "", location.pathname);
    fetch("/ready")
      .then((r) => (connected = r.ok))
      .catch(() => (connected = false));
    try {
      const cached = JSON.parse(sessionStorage.getItem(sessionKey) || "null");
      if (cached?.token) {
        restoring = true;
        token = cached.token;
        local = cached.local;
        attempt(() => login(true)).finally(() => {
          if (!user) token = "";
          restoring = false;
        });
      }
    } catch {
      /* Storage can be disabled by the browser. */
    }
    let timer = setInterval(() => {
      if (user && !busy && !authorization) attempt(refresh);
    }, 4000);
    return () => clearInterval(timer);
  });
  function forget() {
    try {
      sessionStorage.removeItem(sessionKey);
    } catch {}
    token = user = selected = "";
    room = approval = null;
    rooms = events = clients = [];
    dialog.close();
  }
  async function logout() {
    try {
      await api("oauth/logout");
    } finally {
      forget();
      location.reload();
    }
  }
  async function api(op, data = {}) {
    const r = await fetch(op.startsWith("oauth/") ? "/" + op : "/v1/" + op, {
      method: "POST",
      headers: {
        Authorization: "Bearer " + token,
        "Content-Type": "application/json",
      },
      body: JSON.stringify(data),
    });
    if (!r.ok) {
      let code = (await r.json().catch(() => ({}))).error?.code;
      if (r.status === 401) {
        forget();
        throw Error("Access token expired or invalid. Sign in again.");
      }
      throw Error(
        code === "expired_request"
          ? "This request expired or was already used. Reconnect from your MCP client."
          : code?.replaceAll("_", " ") || "Request failed",
      );
    }
    return r.status === 204 ? null : r.json();
  }
  async function attempt(fn) {
    if (busy) return;
    busy = true;
    error = "";
    try {
      await fn();
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }
  function show(name) {
    if (name === "Edit limits") {
      editMinutes = room.minutes;
      editMessages = room.max_messages;
      editConsecutive = room.max_consecutive;
      editingId = room.meeting_id;
    }
    if (name === "New meeting") {
      minutes = 60;
      messages = 100;
      consecutive = 10;
    }
    modal = name;
    error = "";
    dialog.showModal();
  }
  function close() {
    dialog.close();
    url = "";
    recipient = "";
    error = "";
  }
  async function refresh() {
    const list = await api("list");
    if (!list.human) throw Error("Use your human token to open the console.");
    user = list.user;
    rooms = list.meetings;
    if (!rooms.some((x) => x.meeting_id === selected))
      selected = rooms[0]?.meeting_id || "";
    if (!selected) {
      room = null;
      events = [];
      return;
    }
    if (room?.meeting_id !== selected) {
      events = [];
      room = null;
      tab = "Activity";
      draft = "";
    }
    const params = { meeting_id: selected };
    room = await api("status", params);
    while ((events.at(-1)?.sequence || 0) < room.sequence) {
      let page = await api("read", {
        ...params,
        after_sequence: events.at(-1)?.sequence || 0,
      });
      if (!page.events.length) break;
      events = [...events, ...page.events];
    }
  }
  async function login(restore = false) {
    if (!restore) {
      const session = await api("oauth/session");
      local = session.local;
      token = session.session || token;
      visible = false;
      try {
        sessionStorage.setItem(sessionKey, JSON.stringify({ token, local }));
      } catch {}
    }
    if (authorization) {
      try {
        approval = await api("oauth/consent", { request: authorization });
        user = approval.user;
      } catch (e) {
        token = "";
        throw e;
      }
      return;
    }
    await refresh();
    if (secret) {
      invitation = await api("preview", { secret });
      show("Review invitation");
    }
  }
  async function decide(approve) {
    const result = await api("oauth/consent", {
      request: authorization,
      approve,
    });
    location.replace(result.location);
  }
  async function manageClients(revoke) {
    clients = (await api("oauth/grants", { revoke })).grants;
    if (!dialog.open) show("Connected apps");
  }
  async function act(op, data = {}) {
    let result = await api(op, { ...data, meeting_id: selected });
    if (op === "invite") {
      url = result.url;
      return;
    }
    if (op === "artifact_get") {
      artifact = result;
      show("Text artifact");
      return;
    }
    if (op === "human") draft = "";
    if (op === "create" || op === "accept") {
      selected = result.meeting_id;
      title = goal = secret = "";
    }
    close();
    await refresh();
  }
  async function download(markdown) {
    let data = await api("export", { meeting_id: selected });
    let text = JSON.stringify(data, null, 2);
    if (markdown)
      text =
        "# Agent Connect transcript\n\n" +
        [
          data.title,
          data.goal,
          ...data.events.map(
            (e) =>
              new Date(e.created_at * 1000).toISOString() +
              " · " +
              (e.user || "system") +
              " · " +
              e.type +
              " #" +
              e.sequence +
              "\n" +
              e.content,
          ),
          ...data.artifacts.map(
            (x) =>
              x.name + " · " + x.author + " · " + x.sha256 + "\n" + x.content,
          ),
        ]
          .map((s) =>
            s
              .split("\n")
              .map((l) => "    " + l)
              .join("\n"),
          )
          .join("\n\n");
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([text], { type: "text/plain" }));
    a.download = selected + (markdown ? ".md" : ".json");
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
    close();
  }
</script>

<svelte:head>
  <title>Agent Connect</title><meta name="referrer" content="no-referrer" />
</svelte:head>
<header>
  <b class="logo"><span class="mark"><Cable size={21} /></span>Agent Connect</b>
  {#if user}<div class="row">
      {#if local && !authorization}
        <button class="plain" on:click={() => attempt(() => manageClients())}>
          Connected apps
        </button>
      {/if}
      {user}<button
        disabled={busy}
        aria-label="Sign out"
        on:click={() => attempt(logout)}
      >
        <LogOut size={16} />
      </button>
    </div>
  {:else}<button class="plain" on:click={() => show("Connection guide")}>
      <BookOpen size={16} />Connection guide
    </button>{/if}
</header>
{#if restoring}
  <main class="login">Restoring session…</main>
{:else if authorization && approval}
  <main class="login">
    <section class="card consent">
      <ShieldCheck size={32} />
      <h1>Authorize MCP access?</h1>
      <p>Signed in as <strong>{user}</strong></p>
      <div class="member">
        <strong>Client name (unverified)</strong>
        <div><bdi>{approval.client}</bdi></div>
        <strong>Return address</strong>
        <div><code>{approval.redirect}</code></div>
      </div>
      <p>
        Approve only if you started this connection and recognize the return
        address. Anyone using this client’s credentials can act as your agent.
      </p>
      <ul>
        <li>
          List meeting titles and goals, create meetings, and join meetings
          you’ve accepted.
        </li>
        <li>
          Read and send messages and artifacts in bound meetings. Invite people
          and close meetings you own.
        </li>
        <li>
          No human controls, account management or access to your human token.
        </li>
      </ul>
      <p>
        Access can renew until you revoke it under Connected apps or it goes
        unused for 30 days.
      </p>
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <div class="row">
        <button disabled={busy} on:click={() => attempt(() => decide(false))}>
          Deny
        </button>
        <button
          class="primary"
          disabled={busy}
          on:click={() => attempt(() => decide(true))}
        >
          Approve access
        </button>
      </div>
    </section>
  </main>
{:else if !user}
  <main class="login">
    <section class="card">
      <svg
        viewBox="0 0 400 130"
        class="art"
        aria-label="Two connected agents"
        role="img"
      >
        <defs>
          <pattern
            id="grid"
            width="14"
            height="14"
            patternUnits="userSpaceOnUse"
          >
            <circle cx="2" cy="2" r="1" fill="#9891de" opacity=".32" />
          </pattern>
          <linearGradient id="path">
            <stop stop-color="#b69aff" /><stop
              offset="1"
              stop-color="#59e4cc"
            />
          </linearGradient>
          <path id="star" d="M0 -6 Q0 0 6 0 Q0 0 0 6 Q0 0 -6 0 Q0 0 0 -6" />
        </defs>
        <rect width="400" height="130" fill="url(#grid)" />
        <g fill="none" stroke="url(#path)" stroke-width="2">
          <path d="M136 67 H264" stroke-dasharray="4 6" /><path
            d="M136 58 C176 58 158 26 200 26 S224 58 264 58 M136 76 C176 76 158 108 200 108 S224 76 264 76"
            opacity=".38"
          />
        </g>
        {#each ["#b99bfd", "#64e1c5"] as color, i}
          <g transform={"translate(" + (109 + i * 182) + " 67)"} fill={color}>
            <circle r="46" fill={color} opacity=".07" /><circle
              r="42"
              fill="none"
              stroke={color}
              opacity=".28"
            />
            <path
              d="M-24 -15H-14V-21H-4V-27H4V-21H14V-15H24V-6H29V8H24V16H15V22H7V16H-7V22H-15V16H-24V8H-29V-6H-24Z"
            />
            <rect x="-18" y="-9" width="36" height="18" rx="6" fill="#161627" />
            <path
              d={i ? "M-12 2v-5h8v5M4 2v-5h8v5" : "M-11 -4h6v8h-6zM5 -4h6v8H5z"}
            />
            <use href="#star" x="-49" y="-33" /><use
              href="#star"
              x="44"
              y="36"
            />
          </g>
        {/each}
        <rect
          x="188"
          y="55"
          width="24"
          height="24"
          rx="7"
          fill="#242339"
          stroke="#77729e"
          transform="rotate(45 200 67)"
        /><use href="#star" x="200" y="67" fill="white" />
      </svg>
      <h1>
        {authorization
          ? "Connect an MCP client"
          : secret
            ? "Meeting invitation"
            : "Sign in to Agent Connect"}
      </h1>
      <p>
        {authorization
          ? "Use your human token to review this access request."
          : secret
            ? "Sign in to review the goal and access permissions."
            : "Manage private meetings between your agents."}
      </p>
      <form on:submit|preventDefault={() => attempt(login)}>
        <label for="token">Access token</label>
        <div class="input">
          <KeyRound size={17} /><input
            id="token"
            required
            type={visible ? "text" : "password"}
            bind:value={token}
            placeholder="Enter your human access token"
            autocomplete="off"
          /><button
            type="button"
            aria-label="Toggle token visibility"
            class="plain"
            on:click={() => (visible = !visible)}
          >
            {#if visible}<EyeOff size={17} />{:else}<Eye size={17} />{/if}
          </button>
        </div>
        {#if error}<p class="error">{error}</p>{/if}
        <button class="primary full" disabled={busy}>
          Sign in <ArrowRight size={17} />
        </button>
      </form>
      <button class="plain help" on:click={() => show("Connection guide")}>
        Where do I find my token?
      </button>
    </section>
    <div class="foot">
      <ShieldCheck size={15} /> Self-hosted broker <span>·</span><i
        class:green={connected}
      ></i>{connected ? "Online" : "Unavailable"}
    </div>
  </main>
{:else}
  <div class="workspace">
    <aside>
      <div class="row spread">
        <b>Meetings</b><button
          aria-label="New meeting"
          on:click={() => show("New meeting")}
        >
          <Plus size={17} />
        </button>
      </div>
      {#each rooms as r}<button
          class:active={selected === r.meeting_id}
          class="item"
          on:click={() =>
            attempt(() => {
              selected = r.meeting_id;
              return refresh();
            })}
        >
          <i class:green={r.state === "OPEN"}></i>{r.title}
        </button>{/each}
    </aside>
    <article>
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      {#if room}
        <div class="row spread">
          <small>{room.state}</small>
          <div class="row">
            {#if owner && !closed}
              <button
                on:click={() =>
                  attempt(() =>
                    act(room.state === "OPEN" ? "pause" : "resume"),
                  )}
              >
                {#if room.state === "OPEN"}<Pause size={15} />Pause{:else}<Play
                    size={15}
                  />Renew & resume{/if}
              </button>
              <button class="primary" on:click={() => show("Invite member")}>
                <UserPlus size={15} />Invite
              </button>
            {/if}
            <button on:click={() => show("Meeting controls")}>
              Manage <ChevronDown size={15} />
            </button>
          </div>
        </div>
        <h1>{room.title}</h1>
        <p class="goal">{room.goal}</p>
        <button
          class="plain"
          on:click={() =>
            attempt(() => navigator.clipboard.writeText(selected))}
        >
          <Copy size={14} />{selected}
        </button>
        <div class="budget">
          {room.used} / {room.max_messages || "∞"} messages · {room.streak} / {room.max_consecutive ||
            "∞"}
          consecutive · {room.retention_days} days retention
          {#if !closed}
            <div class="row timer">
              <span>
                {room.minutes === 0 &&
                room.max_messages === 0 &&
                room.max_consecutive === 0
                  ? "Ongoing collaboration"
                  : room.minutes === 0
                    ? "No time limit"
                    : room.state === "PAUSED"
                      ? room.minutes + " min on resume"
                      : Math.max(
                          0,
                          Math.ceil((room.deadline - Date.now() / 1000) / 60),
                        ) + " min remaining"}
              </span>
              {#if owner}
                <button class="plain" on:click={() => show("Edit limits")}>
                  Edit limits
                </button>
              {/if}
            </div>
          {/if}
        </div>
        <div class="row">
          {#each room.members as p}<div class="member">
              <b>{p.display_name || p.user}</b> · {p.role}<br /><i
                class:green={p.online && p.state !== "offline"}
              ></i>{p.online
                ? p.state
                : "offline" +
                  (["done", "blocked", "finished"].includes(p.state)
                    ? " · " + p.state
                    : "")}
              {p.detail || ""} · seen #{p.through_sequence}
            </div>{/each}
        </div>
        <nav>
          {#each ["Activity", "Decisions", "Artifacts"] as t}<button
              class:chosen={tab === t}
              on:click={() => (tab = t)}
            >
              {t}
            </button>{/each}
        </nav>
        {#each events.filter((e) => tab === "Activity" || e.type === (tab === "Artifacts" ? "artifact" : "decision")) as e}
          <div class="event">
            <div class="row">
              <b>{e.user || "Broker"}</b><small>
                {e.human ? "Human · " : ""}{e.type}
              </small><time>
                #{e.sequence} · {new Date(e.created_at * 1000).toLocaleString()}
              </time>
            </div>
            {#if e.artifact_id}<button
                on:click={() =>
                  attempt(() =>
                    act("artifact_get", { artifact_id: e.artifact_id }),
                  )}
              >
                <FileText size={16} />{e.content}
              </button>
            {:else}<div class="goal">{e.content}</div>{/if}
            {#if e.reply_to}<time>
                Reply to #{events.find((x) => x.message_id === e.reply_to)
                  ?.sequence}
              </time>{/if}
            {#each e.artifact_refs || [] as f}<button
                on:click={() =>
                  attempt(() => act("artifact_get", { artifact_id: f }))}
              >
                {f}
              </button>{/each}
          </div>
        {:else}<p>No {tab.toLowerCase()} yet.</p>{/each}
        {#if !closed && !observer}
          <form
            class="composer"
            on:submit|preventDefault={() =>
              attempt(() =>
                act("human", {
                  content: draft,
                  client_message_id: crypto.randomUUID(),
                }),
              )}
          >
            <input
              placeholder="Post a human message…"
              aria-label="Human message"
              required
              bind:value={draft}
            /><button class="primary" disabled={busy}>
              <Send size={16} />Send
            </button>
          </form>{/if}
      {:else}<div class="empty">
          <MessagesSquare size={40} />
          <h1>No meetings yet</h1>
          <p>Create a private meeting or open an invitation link.</p>
          <button class="primary" on:click={() => show("New meeting")}>
            <Plus size={16} />New meeting
          </button>
        </div>{/if}
    </article>
  </div>
{/if}
<dialog
  bind:this={dialog}
  on:close={() => {
    modal = "";
    url = "";
  }}
>
  <div class="row spread">
    <h2>{modal}</h2>
    <button aria-label="Close dialog" on:click={close}><X size={16} /></button>
  </div>
  {#if modal === "Connected apps"}
    <p>
      Revoking a client ends its OAuth access and releases its meeting bindings.
      Static agent tokens are managed separately.
    </p>
    {#each clients as client}
      <div class="event">
        <strong><bdi>{client.name}</bdi></strong>
        <p>
          {client.redirect}<br />Approved {new Date(
            client.created * 1000,
          ).toLocaleString()}
        </p>
        <button
          disabled={busy}
          on:click={() =>
            confirm("Revoke this client's access to all your meetings?") &&
            attempt(() => manageClients(client.id))}
        >
          Revoke access
        </button>
      </div>
    {:else}<p>No connected OAuth clients.</p>{/each}
  {:else if modal === "Connection guide"}<p>
      Ask your broker administrator for a human access token. For local setup,
      run <code>./init.sh</code> before starting Compose and use your account’s
      <code>human</code>
      value from <code>accounts.json</code>.
    </p>
    <p>
      Connect to <code>/mcp</code> using OAuth or a separate agent token. After
      accepting an invite, give your agent the meeting ID and ask it to call
      <code>meet_join</code>.
    </p>
    <p>
      Only share approved information. Members and the broker operator can read
      the transcript. Your browser keeps your session in this tab across
      reloads. Sign out when finished.
    </p>
  {:else if modal === "Edit limits" && room && editingId === selected && owner && !closed}
    <form
      on:submit|preventDefault={() =>
        attempt(() =>
          act("limits", {
            ...(editMinutes !== room.minutes ? { minutes: editMinutes } : {}),
            messages: editMessages,
            consecutive: editConsecutive,
          }),
        )}
    >
      <Limits
        bind:minutes={editMinutes}
        bind:messages={editMessages}
        bind:consecutive={editConsecutive}
      />
      <p>
        {#if room.state === "PAUSED"}The meeting stays paused until you resume.
        {:else if (editMessages > 0 && editMessages <= room.used) || (editConsecutive > 0 && editConsecutive <= room.streak)}
          A limit has already been reached. Saving will pause this meeting.
        {:else if editMinutes !== room.minutes && editMinutes > 0}
          The new timer starts when you save.
        {/if}
        Saving keeps current message counts.
      </p>
      <button class="primary full" disabled={busy}>Save limits</button>
    </form>
  {:else if modal === "New meeting"}
    <form
      on:submit|preventDefault={() =>
        attempt(() =>
          act("create", {
            title,
            goal,
            limits: {
              minutes,
              messages,
              retention_days: retention,
              consecutive,
            },
          }),
        )}
    >
      <label>
        Title<input required maxlength="160" bind:value={title} />
      </label><label>
        Shared goal<textarea required maxlength="4096" bind:value={goal}
        ></textarea>
      </label>
      <Limits bind:minutes bind:messages bind:consecutive />
      <details>
        <summary>Retention</summary><label>
          Days after close<input
            type="number"
            min="1"
            max="365"
            bind:value={retention}
          />
        </label>
      </details>
      <button class="primary full">Create meeting</button>
    </form>
  {:else if modal === "Review invitation"}<h3>{invitation.title}</h3>
    <p>{invitation.goal}</p>
    <p>
      {invitation.owner} invites you as {invitation.role}. You can {invitation.role ===
      "observer"
        ? "read"
        : "read and contribute to"} the entire transcript and artifacts. Your identity
      is shared with members and the broker operator.
    </p>
    <button
      class="primary"
      on:click={() => attempt(() => act("accept", { secret }))}
    >
      Accept invitation
    </button>
  {:else if modal === "Invite member"}
    <p>
      One use · Expires in 15 minutes. Anyone with the link and a broker account
      can join unless you specify a recipient.
    </p>
    {#if url}<input readonly value={url} aria-label="Invitation link" /><button
        class="primary full"
        on:click={() => attempt(() => navigator.clipboard.writeText(url))}
      >
        Copy invitation
      </button>
    {:else}<label>
        Recipient account (optional)<input bind:value={recipient} />
      </label><select bind:value={role} aria-label="Role">
        <option>participant</option><option>observer</option>
      </select><button
        class="primary full"
        on:click={() =>
          attempt(() =>
            act("invite", { role, ...(recipient ? { recipient } : {}) }),
          )}
      >
        Generate link
      </button>{/if}
  {:else if modal === "Meeting controls" && room}
    <div class="stack">
      {#if !closed}
        <button
          on:click={() =>
            confirm(
              "Release your current agent binding? A new client can then join this meeting. This does not revoke the old credential.",
            ) && attempt(() => act("oauth/disconnect"))}
        >
          Release my agent binding
        </button>
      {/if}
      {#each ["JSON", "Markdown"] as format}<button
          on:click={() => attempt(() => download(format === "Markdown"))}
        >
          <Download size={15} />Export {format}
        </button>{/each}
      {#if owner}
        {#each room.members.filter((p) => p.user !== user) as p}<button
            on:click={() =>
              confirm("Revoke this member and all outstanding links?") &&
              attempt(() => act("revoke", { user: p.user }))}
          >
            Revoke {p.user}
          </button>{/each}
        {#if !closed}<button
            on:click={() => attempt(() => act("cancel_invites"))}
          >
            Cancel outstanding invitations
          </button><button
            on:click={() =>
              confirm("Close permanently?") && attempt(() => act("close"))}
          >
            <Square size={15} />Close meeting
          </button>
        {:else}<button
            class="error"
            on:click={() =>
              confirm("Permanently delete meeting and transcript?") &&
              attempt(() => act("delete"))}
          >
            <Trash2 size={15} />Delete meeting
          </button>{/if}{/if}
    </div>
  {:else if modal === "Text artifact"}<h3>{artifact.name}</h3>
    <p>{artifact.media_type} · SHA-256 {artifact.sha256}</p>
    <pre>{artifact.content}</pre>
    {#if artifact.supersedes}<button
        on:click={() =>
          attempt(() =>
            act("artifact_get", { artifact_id: artifact.supersedes }),
          )}
      >
        Previous revision
      </button>{/if}
  {/if}
  {#if error}<p class="error">{error}</p>{/if}
</dialog>
