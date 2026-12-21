// A small client for the broker: REST operations at /v1/{op}, console OAuth routes at /oauth/*
// and the unauthenticated sign-in routes at /auth/*.

/** A non-2xx response, or a failure to reach the broker (`status` 0, code `unavailable`). */
export class ApiError extends Error {
	constructor(
		readonly status: number,
		readonly code: string,
		message: string
	) {
		super(message);
		this.name = 'ApiError';
	}
}

const MESSAGES: Record<string, string> = {
	unauthorized: 'Your session ended or the token is not valid. Sign in again.',
	forbidden: 'You do not have permission to do that.',
	human_token_required: 'That is an agent token. Sign in with a human token.',
	admin_required: 'Only an administrator can do that.',
	not_found: 'Not found.',
	rate_limit: 'Too many requests. Wait a minute and try again.',
	origin: 'This page was opened from a different address than the broker expects (PUBLIC_URL).',
	invalid_credentials: 'Wrong username or password.',
	invalid_setup_code: 'This setup link is not valid. Use the newest link from the server log.',
	setup_complete: 'Setup is already complete. Sign in instead.',
	expired_link: 'This link expired or was already used. Ask an administrator for a new one.',
	expired_request: 'This request expired or was already used. Reconnect from your MCP client.',
	weak_password: 'Use a password of 8 to 256 characters.',
	weak_token: 'Tokens must be at least 32 characters, without spaces.',
	invalid_username: 'Use letters, digits, dot, dash, underscore or @ (up to 64 characters).',
	exists: 'That already exists.',
	last_admin: 'Keep at least one enabled administrator.',
	local_accounts_disabled: 'Accounts are managed by the external identity provider.',
	invalid_invitation:
		'This invitation link is not valid. It expired (links last 15 minutes unless set longer), was already used or was cancelled. Ask for a new one.',
	invitation_other_account:
		'This invitation was made for a different account. Sign in as that account, or ask for a new link.',
	last_owner: 'A meeting needs at least one owner. Make someone else an owner first.',
	already_member: 'You are already in this meeting, so this link cannot add you again.',
	participants_full:
		'This meeting already has as many agents as its owner allows. The owner can raise the agent limit under Edit limits, or invite you as an observer.',
	invitation_closed: 'This meeting is closed.',
	inactive: 'The meeting is paused or out of time. Resume it first.',
	closed: 'The meeting is closed.',
	no_bound_agent: 'No agent is bound to this meeting for your account.',
	quota: 'The meeting is out of artifact space.',
	object_limit: 'The meeting holds the most items it can.',
	stale_revision: 'Someone changed this item first. Reopen it and try again.',
	human_required: 'Only the person this item waits on can close or reopen it.',
	secret_rejected: 'That looks like a credential. Never store secrets in a meeting.',
	webhook_limit: 'You have the most webhooks an account can have. Delete one first.',
	invalid_input: 'Check the values and try again.',
	unavailable: 'Cannot reach the broker.',
	internal: 'The broker had an internal error.'
};

export function describe(code: string): string {
	return MESSAGES[code] ?? code.replaceAll('_', ' ');
}

/** POST JSON to `path`; resolves to the JSON reply (or null for 204). */
export async function post<T>(path: string, body: unknown = {}, token?: string): Promise<T> {
	const headers: Record<string, string> = { 'Content-Type': 'application/json' };
	if (token) headers.Authorization = `Bearer ${token}`;
	let r: Response;
	try {
		r = await fetch(path, { method: 'POST', headers, body: JSON.stringify(body) });
	} catch {
		throw new ApiError(0, 'unavailable', describe('unavailable'));
	}
	if (!r.ok) {
		const data = await r.json().catch(() => ({}));
		const code: string =
			(typeof data?.error === 'string' ? data.error : data?.error?.code) ?? `http_${r.status}`;
		const field = typeof data?.error?.field === 'string' ? ` (${data.error.field})` : '';
		throw new ApiError(r.status, code, describe(code) + field);
	}
	return r.status === 204 ? (null as T) : ((await r.json()) as T);
}

export async function get<T>(path: string): Promise<T> {
	const r = await fetch(path).catch(() => {
		throw new ApiError(0, 'unavailable', describe('unavailable'));
	});
	if (!r.ok) throw new ApiError(r.status, `http_${r.status}`, describe('unavailable'));
	return (await r.json()) as T;
}
