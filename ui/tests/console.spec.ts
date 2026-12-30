import { createHash } from 'node:crypto';
import { expect, test, type Page } from '@playwright/test';
import { TOKENS } from './tokens.js';
import { errors, setupLink, signInWithPassword, signInWithToken } from './helpers.js';

// One broker for the whole file; the tests build on each other's state.
test.describe.configure({ mode: 'serial' });

const sha = (s: string) => createHash('sha256').update(s).digest('hex');
const budget = (page: Page) => page.locator('.budget');

test('accounts-file tokens sign in before any admin exists', async ({ browser, page }) => {
	const pageErrors = errors(page);
	await page.goto('/');
	await expect(page).toHaveURL(/\/login$/);
	await expect(page.getByText('No administrator exists yet')).toBeVisible();
	await signInWithToken(page, TOKENS.alice.human);

	const key = await page.evaluate(
		() => JSON.parse(localStorage.getItem('agent-connect.console')!).token as string
	);
	expect(key.startsWith('acs_')).toBe(true);
	await page.reload();
	await expect(page.getByRole('button', { name: 'Sign out' })).toBeVisible();

	// Agent tokens cannot open the console (a separate browser profile: tabs share a session).
	const other = await browser.newPage();
	await other.goto('/login');
	await other.getByRole('tab', { name: 'Access token' }).click();
	await other.getByLabel('Human access token').fill(TOKENS.bob.agent);
	await other.getByRole('button', { name: 'Sign in', exact: true }).click();
	await expect(other.getByRole('alert')).toContainText('agent token');
	await other.close();
	expect(pageErrors).toEqual([]);
});

test('the help page is public and walks through the flow', async ({ page }) => {
	const pageErrors = errors(page);
	await page.goto('/login');
	await page.getByRole('link', { name: /how Agent Connect works/i }).click();
	await expect(page).toHaveURL(/\/help$/);
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('How Agent Connect works');
	await expect(page.getByText(/\/mcp$/).first()).toBeVisible();
	await page.getByRole('link', { name: 'Tell your agent to join' }).click();
	await expect(page.getByRole('heading', { name: 'Tell your agent to join' })).toBeInViewport();
	await expect(page.getByRole('link', { name: 'Sign in' })).toBeVisible();
	expect(pageErrors).toEqual([]);
});

test('meetings: limits, pause, invite, human messages', async ({ browser, page }) => {
	const pageErrors = errors(page);
	await page.goto('/login');
	await signInWithToken(page, TOKENS.alice.human);

	await page.getByRole('button', { name: 'New meeting' }).first().click();
	await page.getByLabel('Title').fill('Browser demo');
	await page.getByLabel('Shared goal').fill('<script>alert(123)</script>');
	await page.getByLabel('Time limit').selectOption({ label: 'No time limit' });
	await page.getByRole('button', { name: 'Create meeting' }).click();
	await expect(page.getByRole('heading', { name: 'Browser demo' })).toBeVisible();
	await expect(page.getByText('<script>alert(123)</script>')).toBeVisible();
	await expect(budget(page).getByText('No time limit', { exact: true })).toBeVisible();

	await page.getByRole('button', { name: 'Edit limits' }).click();
	await page.getByLabel('Time limit').selectOption({ label: 'Custom' });
	await page.getByLabel('Minutes (').fill('2880');
	await page.getByRole('button', { name: 'Save limits' }).click();
	await expect(budget(page)).toContainText('2880 min remaining');

	await page.getByRole('button', { name: 'Pause' }).click();
	await expect(budget(page)).toContainText('2880 min on resume');
	await page.getByRole('button', { name: 'Edit limits' }).click();
	await page.getByRole('button', { name: 'Ongoing collaboration' }).click();
	await page.getByRole('button', { name: 'Save limits' }).click();
	await page.getByRole('button', { name: 'Renew & resume' }).click();
	await expect(page.getByRole('button', { name: 'Pause' })).toBeVisible();
	await expect(budget(page)).toContainText('Ongoing collaboration');
	expect((await budget(page).innerText()).split('∞').length - 1).toBe(2);

	await page.getByRole('button', { name: 'Invite' }).click();
	await page.getByRole('button', { name: 'Generate link' }).click();
	const url = await page.getByLabel('Invitation link').inputValue();
	expect(url).toContain('/#invite=');
	await page.getByRole('button', { name: 'Done' }).click();

	// Bob opens the legacy-format link on a phone-sized screen, signs in, accepts.
	const bob = await browser.newPage({ viewport: { width: 390, height: 800 } });
	const bobErrors = errors(bob);
	await bob.goto(url);
	await expect(bob).toHaveURL(/\/login$/);
	await signInWithToken(bob, TOKENS.bob.human);
	await expect(bob).toHaveURL(/\/invite$/); // the secret is gone from the address bar
	await expect(bob.getByRole('heading', { name: 'Browser demo' })).toBeVisible();
	await bob.getByRole('button', { name: 'Accept invitation' }).click();
	await expect(bob).toHaveURL(/\/meetings\//);
	await bob.getByLabel('Human message').fill('Hello');
	await bob.getByRole('button', { name: 'Send' }).click();
	await expect(bob.locator('.event').getByText('Hello', { exact: true })).toBeVisible();
	await expect(bob.getByRole('button', { name: 'Edit limits' })).toHaveCount(0);
	await expect(page.locator('.event').getByText('Hello', { exact: true })).toBeVisible();
	await bob.close();

	await page.getByRole('button', { name: 'New meeting' }).first().click();
	await page.getByLabel('Title').fill('Ongoing demo');
	await page.getByLabel('Shared goal').fill('Test independent limits');
	await page.getByRole('button', { name: 'Ongoing collaboration' }).click();
	await page.getByRole('button', { name: 'Set total message limit' }).click();
	await page.getByLabel('Total messages', { exact: true }).fill('50');
	await page.getByRole('button', { name: 'Create meeting' }).click();
	await expect(budget(page).getByText('No time limit', { exact: true })).toBeVisible();
	await expect(budget(page)).toContainText('0 / 50');
	await page.getByRole('button', { name: 'Edit limits' }).click();
	await page.getByRole('button', { name: 'Remove total message limit' }).click();
	await page.getByRole('button', { name: 'Save limits' }).click();
	await expect(budget(page)).toContainText('Ongoing collaboration');
	expect([...pageErrors, ...bobErrors]).toEqual([]);
});

test('agent limit: one-on-one by default, clear refusals, owner can allow more', async ({
	browser,
	page
}) => {
	const pageErrors = errors(page);
	const as = (token: string) => ({ Authorization: `Bearer ${token}` });
	const call = async (op: string, data: object, token = TOKENS.alice.agent, status = 200) => {
		const r = await page.request.post(`/v1/${op}`, { headers: as(token), data });
		expect(r.status(), op).toBe(status);
		return r.json();
	};
	const room = (await call('create', { title: 'Agent limit', goal: 'Who can join' }))
		.meeting_id as string;
	const link = async (data: object = {}) =>
		(await call('invite', { meeting_id: room, ...data })).url as string;
	const secret = (url: string) => url.split('#invite=')[1];
	await call('accept', { secret: secret(await link()) }, TOKENS.bob.human);

	await page.goto('/login');
	await signInWithToken(page, TOKENS.alice.human);
	await page.goto(`/meetings/${room}`);
	await expect(budget(page)).toContainText('1 / 1');

	// Full: the dialog says so before a link is made.
	await page.getByRole('button', { name: 'Invite' }).click();
	await expect(page.getByRole('status')).toContainText('already has 1 of 1 other agent');
	await expect(page.getByRole('button', { name: 'Generate link' })).toBeDisabled();
	await page.getByLabel('Role', { exact: true }).selectOption('observer');
	await expect(page.getByRole('button', { name: 'Generate link' })).toBeEnabled();
	await page.getByRole('button', { name: 'Cancel' }).click();

	// Opening a link you cannot use says why.
	const own = await link({ role: 'observer' });
	await page.goto(own);
	await expect(page.getByRole('alert')).toContainText('already in this meeting');
	const named = await browser.newPage();
	await named.goto('/login');
	await signInWithToken(named, TOKENS.bob.human);
	await named.goto(await link({ role: 'observer', recipient: 'alice' }));
	await expect(named.getByRole('alert')).toContainText('made for a different account');
	await named.close();

	// The owner allows any number of agents; participant links work again.
	await page.goto(`/meetings/${room}`);
	await page.getByRole('button', { name: 'Edit limits' }).click();
	await page.getByRole('button', { name: 'Allow any number of agents' }).click();
	await page.getByRole('button', { name: 'Save limits' }).click();
	await expect(budget(page)).toContainText('1 / ∞');
	await expect(page.locator('li.system').last()).toContainText('Agent limit removed');
	await page.getByRole('button', { name: 'Invite' }).click();
	await expect(page.getByRole('button', { name: 'Generate link' })).toBeEnabled();
	expect(pageErrors).toEqual([]);
});

test('artifacts open in a side panel with a safe Markdown preview', async ({ context, page }) => {
	const pageErrors = errors(page);
	let alerted = false;
	page.on('dialog', (d) => {
		alerted = true;
		void d.dismiss();
	});
	await context.grantPermissions(['clipboard-read', 'clipboard-write']);
	const agent = { Authorization: `Bearer ${TOKENS.alice.agent}` };
	const call = async (op: string, data: object) => {
		const r = await page.request.post(`/v1/${op}`, { headers: agent, data });
		expect(r.status(), op).toBe(200);
		return r.json();
	};
	const room = (await call('create', { title: 'Artifact demo', goal: 'Preview Markdown' }))
		.meeting_id as string;
	await call('join', { meeting_id: room });
	const content = [
		'# Rollout plan',
		'',
		'1. **Read path** first',
		'2. Backfill with `jobs`',
		'',
		'<script>alert(1)</script>',
		'<img src=x onerror="alert(2)">',
		'[bad](javascript:alert(3)) [docs](https://example.org/docs)',
		'![chart](https://example.org/chart.png)'
	].join('\n');
	await call('artifact_put', {
		meeting_id: room,
		name: 'PLAN.md',
		media_type: 'text/markdown',
		content,
		client_id: 'plan-1'
	});

	await page.goto('/login');
	await signInWithToken(page, TOKENS.alice.human);
	await page.goto(`/meetings/${room}`);
	await page.getByRole('tab', { name: /Artifacts/ }).click();
	await page.getByRole('button', { name: 'PLAN.md' }).click();

	const panel = page.getByRole('complementary', { name: 'Artifact PLAN.md' });
	await expect(panel).toBeVisible();
	await expect(page.getByRole('dialog')).toHaveCount(0);
	await expect(panel.getByRole('heading', { name: 'Rollout plan' })).toBeVisible();
	await expect(panel.locator('.markdown strong')).toHaveText('Read path');
	// Raw HTML shows as text; no script, image or javascript: link makes it into the page.
	await expect(panel.getByText('<script>alert(1)</script>')).toBeVisible();
	await expect(panel.locator('.markdown script, .markdown img')).toHaveCount(0);
	await expect(panel.locator('.markdown a[href^="javascript"]')).toHaveCount(0);
	await expect(panel.getByRole('link', { name: 'docs' })).toHaveAttribute('target', '_blank');
	await expect(panel.getByRole('link', { name: 'Image: chart' })).toBeVisible();

	await panel.getByRole('tab', { name: 'Raw' }).click();
	await expect(panel.locator('pre.raw')).toHaveText(content);
	await panel.getByRole('button', { name: 'Copy artifact' }).click();
	await expect(panel.getByRole('button', { name: 'Copy artifact' })).toHaveText(/Copied/);
	expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(content);

	// The meeting stays usable beside the panel.
	await expect(page.getByLabel('Human message')).toBeVisible();
	await page.keyboard.press('Escape');
	await expect(panel).toHaveCount(0);
	expect(alerted).toBe(false);
	expect(pageErrors).toEqual([]);
});

test('activity: message cards, scrolling under a fixed header, remembered order', async ({
	page
}) => {
	const pageErrors = errors(page);
	const agent = { Authorization: `Bearer ${TOKENS.alice.agent}` };
	const call = async (op: string, data: object) => {
		const r = await page.request.post(`/v1/${op}`, { headers: agent, data });
		expect(r.status(), op).toBe(200);
		return r.json();
	};
	const room = (
		await call('create', {
			title: 'Long discussion',
			goal: 'Scroll test',
			limits: { minutes: 0, messages: 0, consecutive: 0 }
		})
	).meeting_id as string;
	await call('join', { meeting_id: room });
	const send = (n: number, extra: object = {}) =>
		call('send', {
			meeting_id: room,
			client_message_id: `m${n}`,
			type: n === 3 ? 'decision' : 'message',
			content: `Point **${n}**\n\n- detail a\n- detail b`,
			...extra
		});
	const first = await send(1);
	for (let n = 2; n <= 24; n++) await send(n);
	await send(25, { reply_to: first.message_id, content: 'Answering the *first* point' });

	await page.goto('/login');
	await signInWithToken(page, TOKENS.alice.human);
	await page.goto(`/meetings/${room}`);
	const cards = page.locator('article.event');
	await expect(cards).toHaveCount(25);
	// Markdown renders and times are machine-readable.
	await expect(cards.first().locator('strong')).toHaveText('1');
	await expect(cards.first().locator('time')).toHaveAttribute('datetime', /^\d{4}-\d\d-\d\dT/);
	await expect(page.locator('article.event.decision')).toHaveCount(1);

	// Oldest first starts at the bottom; the header stays while the activity scrolls.
	const last = cards.last();
	await expect(last).toBeInViewport();
	await expect(cards.first()).not.toBeInViewport();
	await expect(page.getByRole('heading', { name: 'Long discussion' })).toBeInViewport();
	await expect(page.getByRole('tab', { name: /Activity/ })).toBeInViewport();

	// A reply jumps to the message it answers.
	await last.getByRole('button', { name: /Reply to #\d+ from alice/ }).click();
	await expect(cards.first()).toBeInViewport();
	await expect(page.getByRole('button', { name: 'Jump to latest' })).toBeVisible();
	await page.getByRole('button', { name: 'Jump to latest' }).click();
	await expect(last).toBeInViewport();

	// Newest first, and hidden details, are remembered across reloads.
	await page.getByRole('button', { name: 'Sort: oldest first' }).click();
	await expect(cards.first()).toContainText('Answering the first point');
	await page.getByRole('button', { name: 'Hide details' }).click();
	await expect(page.locator('.budget')).toHaveCount(0);
	await page.reload();
	await expect(page.getByRole('button', { name: 'Sort: newest first' })).toBeVisible();
	await expect(cards.first()).toContainText('Answering the first point');
	await expect(cards.first()).toBeInViewport();
	await expect(page.locator('.budget')).toHaveCount(0);
	await page.getByRole('button', { name: 'Show details' }).click();
	await page.getByRole('button', { name: 'Sort: newest first' }).click();
	await expect(page.locator('.budget')).toBeVisible();

	// A message can be shown raw.
	await cards.first().hover();
	await cards.first().getByRole('button', { name: 'Show raw text' }).click();
	await expect(cards.first().locator('pre.raw')).toContainText('Point **1**');
	expect(pageErrors).toEqual([]);
});

test('tracked items: tree, human sign-off, facts with history, corrections', async ({ page }) => {
	const pageErrors = errors(page);
	const agent = { Authorization: `Bearer ${TOKENS.alice.agent}` };
	const call = async (op: string, data: object) => {
		const r = await page.request.post(`/v1/${op}`, { headers: agent, data });
		expect(r.status(), op).toBe(200);
		return r.json();
	};
	const room = (
		await call('create', {
			title: 'Whisper integration',
			goal: 'Track what is open',
			limits: { minutes: 0, messages: 0, consecutive: 0 }
		})
	).meeting_id as string;
	await call('join', { meeting_id: room, display_name: 'Clyops Agent' });
	let n = 0;
	const put = (data: object) =>
		call('object_put', { meeting_id: room, client_id: `o${++n}`, ...data });
	await put({ kind: 'question', data: { title: 'Use staging first?', owner: 'Tom C' } });
	const aws = await put({
		kind: 'action',
		data: {
			title: 'Create the AWS resources',
			owner: 'Tom C',
			due: '2026-12-31',
			links: [{ url: 'https://gitlab.example/mr/12', title: 'MR 12' }]
		}
	});
	await put({ kind: 'action', parent_id: aws.object_id, data: { title: 'Create the queue' } });
	await put({
		kind: 'decision',
		data: {
			title: 'Ship the read path first',
			body: 'Readers, then **writers**',
			needs_human: 'alice'
		}
	});
	const fact = await put({ kind: 'fact', key: 'prod.image_tag', data: { value: 'b0d67cd3' } });
	await put({ object_id: fact.object_id, revision: 1, data: { value: 'c1e2f3a4' } });
	const wrong = await call('send', {
		meeting_id: room,
		client_message_id: 'wrong',
		type: 'message',
		content: 'The fingerprints were redone'
	});
	await call('send', {
		meeting_id: room,
		client_message_id: 'fix',
		type: 'message',
		content: 'Correction: they were not redone yet',
		corrects: wrong.message_id
	});

	await page.goto('/login');
	await signInWithToken(page, TOKENS.alice.human);
	await page.goto(`/meetings/${room}`);

	// Activity: changes are compact lines, the agent shows who it acts for, corrections link up.
	await expect(page.locator('li.objline')).toHaveCount(6);
	await expect(page.locator('li.objline').first()).toContainText(
		'Question opened: Use staging first?'
	);
	const cards = page.locator('article.event');
	await expect(cards.first().locator('.who')).toContainText('Clyops Agent');
	await expect(cards.first().locator('.who')).toContainText('agent for alice');
	await expect(cards.first()).toHaveClass(/corrected/);
	await cards
		.first()
		.getByRole('button', { name: /Corrected in #\d+/ })
		.click();
	await expect(cards.last().getByRole('button', { name: /Corrects #\d+/ })).toBeVisible();

	// Items: what needs me, then what waits on whom, with steps under their parent.
	await page.getByRole('tab', { name: /Items/ }).click();
	const needs = page.getByRole('region', { name: 'Needs you' });
	await expect(needs).toContainText('Ship the read path first');
	const tom = page.getByRole('region', { name: 'Waiting on Tom C' });
	await expect(tom.locator('li.item')).toHaveCount(3);
	await expect(tom.locator('li.item li.item')).toContainText('Create the queue');

	// Opening an item shows its details; links open elsewhere.
	await tom.getByRole('button', { name: 'Create the AWS resources' }).click();
	const panel = page.getByRole('complementary', { name: /Action Create the AWS resources/ });
	await expect(panel.getByRole('link', { name: /MR 12/ })).toHaveAttribute('target', '_blank');
	await expect(panel).toContainText('Create the queue');
	await panel.getByRole('button', { name: 'in progress' }).click();
	await expect(panel.locator('.meta')).toContainText('in progress');

	// Only the named human can sign off; doing so records who closed it.
	await needs.getByRole('button', { name: 'Ship the read path first' }).click();
	const decision = page.getByRole('complementary', { name: /Decision Ship the read path first/ });
	await expect(decision).toContainText('This waits on you');
	await expect(decision.locator('.markdown strong')).toHaveText('writers');
	await decision.getByRole('button', { name: 'decided' }).click();
	await decision.getByLabel('Outcome').fill('Agreed: readers first');
	await decision.getByRole('button', { name: 'Save' }).click();
	await expect(decision).toContainText('Signed off by alice');
	await expect(decision.locator('.result')).toContainText('Agreed: readers first');
	await expect(page.getByRole('region', { name: 'Needs you' })).toHaveCount(0);
	await page.keyboard.press('Escape');

	// A person can add an item too.
	await page.getByRole('button', { name: 'New item' }).click();
	await page.getByLabel('Title').fill('Who sends to the verify queue?');
	await page.getByRole('button', { name: 'Create', exact: true }).click();
	await expect(page.getByRole('region', { name: 'Unassigned' })).toContainText(
		'Who sends to the verify queue?'
	);

	// Facts keep the value they replaced; the tab is remembered.
	await page.getByRole('tab', { name: /Facts/ }).click();
	const row = page.locator('table.facts tbody tr');
	await expect(row).toHaveCount(1);
	await expect(row).toContainText('prod.image_tag');
	await expect(row).toContainText('c1e2f3a4');
	await expect(row).toContainText('b0d67cd3');
	await page.reload();
	await expect(page.getByRole('tab', { name: /Facts/ })).toHaveAttribute('aria-selected', 'true');
	await page.getByRole('tab', { name: /Activity/ }).click();

	// The agent cannot reopen what the human signed off.
	const closed = (await call('object_list', { meeting_id: room, kind: 'decision' })).objects[0];
	const r = await page.request.post('/v1/object_put', {
		headers: agent,
		data: {
			meeting_id: room,
			client_id: 'reopen',
			object_id: closed.object_id,
			revision: closed.revision,
			data: { state: 'proposed' }
		}
	});
	expect(r.status()).toBe(403);
	expect((await r.json()).error.code).toBe('human_required');
	expect(pageErrors).toEqual([]);
});

test('owners: make someone an owner, then step down', async ({ page }) => {
	const pageErrors = errors(page);
	const as = (token: string) => ({ Authorization: `Bearer ${token}` });
	const call = async (op: string, data: object, token = TOKENS.alice.agent) => {
		const r = await page.request.post(`/v1/${op}`, { headers: as(token), data });
		expect(r.status(), op).toBe(200);
		return r.json();
	};
	const room = (await call('create', { title: 'Handover', goal: 'Give it to Bob' }))
		.meeting_id as string;
	const url = (await call('invite', { meeting_id: room })).url as string;
	await call('accept', { secret: url.split('#invite=')[1] }, TOKENS.bob.human);

	await page.goto('/login');
	await signInWithToken(page, TOKENS.alice.human);
	await page.goto(`/meetings/${room}`);
	await page.getByRole('button', { name: 'Manage' }).click();
	await page.getByLabel('Role of bob').selectOption('owner');
	await page.getByRole('button', { name: 'Make owner' }).click();
	await expect(page.getByLabel('Role of bob')).toHaveValue('owner');

	await page.getByLabel('Role of alice').selectOption('participant');
	await page.getByRole('button', { name: 'Become participant' }).click();
	// No longer an owner: the role controls are gone.
	await expect(page.getByLabel('Role of bob')).toHaveCount(0);
	const status = await call('status', { meeting_id: room });
	expect(
		Object.fromEntries(
			(status.members as { user: string; role: string }[]).map((p) => [p.user, p.role])
		)
	).toEqual({ alice: 'participant', bob: 'owner' });
	expect(pageErrors).toEqual([]);
});

test('webhooks: each account manages its own; the secret is shown once', async ({ page }) => {
	const pageErrors = errors(page);
	await page.goto('/login');
	await signInWithToken(page, TOKENS.alice.human);
	await page.getByRole('link', { name: 'Webhooks' }).click();
	await expect(page.getByText('No webhooks yet.')).toBeVisible();

	await page.getByRole('button', { name: 'New webhook' }).click();
	await page.getByLabel('URL').fill('https://hooks.example.invalid/agent-connect');
	await page.getByLabel('Every event').uncheck();
	await page.getByRole('button', { name: 'Create webhook' }).click();
	await expect(page.getByLabel('Signing secret')).toHaveValue(/^whsec_/);
	await page.getByRole('button', { name: 'Done' }).click();

	const row = page.locator('tbody tr');
	await expect(row).toContainText('hooks.example.invalid');
	await expect(row).toContainText('question, decision, object, intervention');
	await row.getByRole('button', { name: 'Turn off' }).click();
	await expect(row.locator('.badge')).toHaveText('Off');

	// Another account does not see it.
	const r = await page.request.post('/v1/webhooks', {
		headers: { Authorization: `Bearer ${TOKENS.bob.agent}` },
		data: {}
	});
	expect((await r.json()).webhooks).toEqual([]);

	await row.getByRole('button', { name: 'Delete' }).click();
	await page.getByRole('button', { name: 'Delete webhook' }).click();
	await expect(page.getByText('No webhooks yet.')).toBeVisible();
	expect(pageErrors).toEqual([]);
});

test('setup claims an accounts-file name; its token keeps working', async ({ browser, page }) => {
	await page.goto(setupLink());
	await page.getByLabel('Username').fill('alice');
	await page.getByLabel(/^Password/).fill('alice-password');
	await page.getByLabel('Repeat password').fill('alice-password');
	await page.getByRole('button', { name: 'Create administrator' }).click();
	await expect(page).toHaveURL(/\/admin\/users$/);
	await expect(page.getByRole('row', { name: /alice/ })).toContainText('admin');
	// Alice keeps her meetings.
	await expect(page.getByRole('link', { name: /Browser demo/ })).toBeVisible();

	// The setup link is spent.
	const again = await browser.newPage();
	await again.goto(setupLink());
	await again.getByLabel('Username').fill('mallory');
	await again.getByLabel(/^Password/).fill('mallory-password');
	await again.getByLabel('Repeat password').fill('mallory-password');
	await again.getByRole('button', { name: 'Create administrator' }).click();
	await expect(again.getByRole('alert')).toBeVisible();
	await again.close();

	// Both sign-in methods work for alice.
	const token = await browser.newPage();
	await token.goto('/login');
	await signInWithToken(token, TOKENS.alice.human);
	await token.close();
	const password = await browser.newPage();
	await password.goto('/login');
	await signInWithPassword(password, 'alice', 'alice-password');
	await password.close();
});

test('admins create users, set token values and import the file', async ({ browser, page }) => {
	const pageErrors = errors(page);
	await page.goto('/login');
	await signInWithPassword(page, 'alice', 'alice-password');
	await page.getByRole('link', { name: 'Users' }).click();
	await expect(page.getByRole('row', { name: /bob/ })).toContainText('accounts file');

	await page.getByRole('button', { name: 'New user' }).click();
	await page.getByLabel('Username').fill('carol');
	await page.getByRole('button', { name: 'Create user' }).click();
	const link = await page.getByRole('textbox', { name: 'Set-password link' }).inputValue();
	expect(link).toContain('/activate#code=aci_');
	await page.getByRole('button', { name: 'Done' }).click();

	const carol = await browser.newPage();
	await carol.goto(link);
	await expect(carol.getByText('Choose a password for carol')).toBeVisible();
	await carol.getByLabel('New password').fill('carol-password');
	await carol.getByLabel('Repeat password').fill('carol-password');
	await carol.getByRole('button', { name: 'Set password and sign in' }).click();
	await expect(carol.getByRole('button', { name: 'Sign out' })).toBeVisible();
	await expect(carol.getByRole('link', { name: 'Users' })).toHaveCount(0);

	// Carol creates her own agent token; it is shown once.
	await carol.getByRole('link', { name: 'Tokens' }).click();
	await carol.getByRole('button', { name: 'New token' }).click();
	await carol.getByLabel('Name').fill('laptop');
	await expect(carol.getByLabel('Value')).toHaveCount(0);
	await carol.getByRole('button', { name: 'Create token' }).click();
	const generated = await carol.getByRole('textbox', { name: 'agent token “laptop”' }).inputValue();
	expect(generated.startsWith('acg_')).toBe(true);
	await carol.getByRole('button', { name: 'Done' }).click();
	const list = await carol.request.post('/v1/list', {
		headers: { Authorization: `Bearer ${generated}` },
		data: {}
	});
	expect((await list.json()).user).toBe('carol');
	await carol.close();

	// Alice gives carol a human token whose value she already has, by SHA-256.
	const chosen = 'carol-chosen-human-token-0123456789abcdef';
	await page.goto('/settings/tokens?user=carol');
	await expect(page.getByRole('heading', { name: 'Tokens for carol' })).toBeVisible();
	await page.getByRole('button', { name: 'New token' }).click();
	await page.getByLabel('Name').fill('Carried over');
	await page.getByRole('tab', { name: 'Human' }).click();
	await page.getByLabel('Value').selectOption({ label: "Use an existing token's SHA-256" });
	await page.getByLabel('SHA-256 (64 hex characters)').fill(sha(chosen));
	await page.getByRole('button', { name: 'Save token' }).click();
	await expect(page.getByRole('row', { name: /Carried over/ })).toBeVisible();
	const viaChosen = await browser.newPage();
	await viaChosen.goto('/login');
	await signInWithToken(viaChosen, chosen);
	await viaChosen.close();

	// Import copies bob's file hashes; his tokens keep working.
	await page.goto('/admin/users');
	await page.getByRole('button', { name: 'Import accounts file' }).click();
	await page.getByRole('button', { name: 'Import', exact: true }).click();
	await expect(page.getByText(/Imported \d+ tokens?/)).toBeVisible();
	await page.goto('/settings/tokens?user=bob');
	await expect(page.getByRole('row', { name: /Imported agent token/ })).toBeVisible();
	await expect(page.getByRole('row', { name: /Accounts file/ })).toHaveCount(0);
	const bob = await browser.newPage();
	await bob.goto('/login');
	await signInWithToken(bob, TOKENS.bob.human);
	await bob.close();

	// Disabling blocks file tokens too; enabling restores them.
	await page.goto('/admin/users');
	await page.getByRole('button', { name: 'Disable bob' }).click();
	await page.getByRole('button', { name: 'Disable account' }).click();
	await expect(page.getByRole('row', { name: /bob/ })).toContainText('disabled');
	const blocked = await page.request.post('/v1/list', {
		headers: { Authorization: `Bearer ${TOKENS.bob.agent}` },
		data: {}
	});
	expect(blocked.status()).toBe(401);
	await page.getByRole('button', { name: 'Enable bob' }).click();
	await expect(page.getByRole('row', { name: /bob/ })).not.toContainText('disabled');
	const back = await page.request.post('/v1/list', {
		headers: { Authorization: `Bearer ${TOKENS.bob.agent}` },
		data: {}
	});
	expect(back.status()).toBe(200);
	expect(pageErrors).toEqual([]);
});

test('OAuth consent through the legacy /?authorize= redirect', async ({ page }) => {
	const redirect = 'http://127.0.0.1:19991/callback';
	const verifier = 'a'.repeat(64);
	const challenge = createHash('sha256').update(verifier).digest('base64url');
	const base = test.info().project.use.baseURL!;
	const reg = await page.request.post('/oauth/register', {
		data: { client_name: 'Browser test', redirect_uris: [redirect] }
	});
	const client = (await reg.json()).client_id as string;
	const query = new URLSearchParams({
		client_id: client,
		response_type: 'code',
		scope: 'connect:agent',
		redirect_uri: redirect,
		state: 'test',
		resource: `${base}/mcp`,
		code_challenge: challenge,
		code_challenge_method: 'S256'
	});
	await page.route(`${redirect}*`, (r) => r.fulfill({ body: 'Callback received' }));
	await page.goto(`/oauth/authorize?${query}`);
	await expect(page).toHaveURL(/\/login$/);
	await signInWithPassword(page, 'alice', 'alice-password');
	await expect(page).toHaveURL(/\/authorize\?request=/);
	await expect(page.getByText('Browser test', { exact: true })).toBeVisible();
	await page.reload();
	await page.getByRole('button', { name: 'Approve access' }).click();
	await page.waitForURL(`${redirect}*`);
	const fields = new URL(page.url()).searchParams;
	expect(fields.get('state')).toBe('test');
	const exchange = await page.request.post('/oauth/token', {
		form: {
			client_id: client,
			grant_type: 'authorization_code',
			code: fields.get('code')!,
			code_verifier: verifier,
			redirect_uri: redirect
		}
	});
	const access = (await exchange.json()).access_token as string;
	const tools = () =>
		page.request
			.post('/mcp', {
				headers: { Authorization: `Bearer ${access}` },
				data: { jsonrpc: '2.0', id: 1, method: 'tools/list' }
			})
			.then((r) => r.status());
	expect(await tools()).toBe(200);

	await page.goto('/settings/apps');
	await page
		.getByRole('row', { name: /Browser test/ })
		.getByRole('button', { name: 'Disconnect' })
		.click();
	await page.getByRole('dialog').getByRole('button', { name: 'Disconnect' }).click();
	await expect(page.getByText('No apps connected')).toBeVisible();
	expect(await tools()).toBe(401);
});

test('the session is shared by tabs, and signing out ends it everywhere', async ({ page }) => {
	await page.goto('/login');
	await signInWithPassword(page, 'alice', 'alice-password');
	const key = await page.evaluate(
		() => JSON.parse(localStorage.getItem('agent-connect.console')!).token as string
	);

	// A new tab opens signed in.
	const other = await page.context().newPage();
	await other.goto('/settings/tokens');
	await expect(other.getByRole('button', { name: 'Sign out' })).toBeVisible();

	await page.getByRole('button', { name: 'Sign out' }).click();
	await expect(page).toHaveURL(/\/login$/);
	expect(await page.evaluate(() => localStorage.getItem('agent-connect.console'))).toBeNull();
	await expect(other).toHaveURL(/\/login$/);
	await other.close();
	const after = await page.request.post('/v1/list', {
		headers: { Authorization: `Bearer ${key}` },
		data: {}
	});
	expect(after.status()).toBe(401);
});
