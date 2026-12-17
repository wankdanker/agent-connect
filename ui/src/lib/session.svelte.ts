// The console session: a bearer kept in this tab's sessionStorage (`agent-connect.console`,
// the same key and shape as earlier consoles, so a reload after an upgrade stays signed in).
//
// Locally the bearer is a 12-hour `acs_` session from a password or token sign-in; with an
// external issuer it is the pasted access token itself.

import { ApiError, post } from './api.js';
import type { Me } from './types.js';

const KEY = 'agent-connect.console';
const RETURN = 'agent-connect.return';

function read<T>(key: string): T | null {
	try {
		return JSON.parse(sessionStorage.getItem(key) ?? 'null') as T | null;
	} catch {
		return null;
	}
}

function write(key: string, value: unknown) {
	try {
		if (value === null) sessionStorage.removeItem(key);
		else sessionStorage.setItem(key, JSON.stringify(value));
	} catch {
		/* Storage can be disabled by the browser. */
	}
}

/** Where to go after signing in: kept out of the URL because it can carry an invitation secret. */
export function setReturn(path: string | null) {
	write(RETURN, path);
}

export function takeReturn(): string {
	const path = read<string>(RETURN);
	write(RETURN, null);
	return path && path.startsWith('/') && !path.startsWith('//') ? path : '/';
}

class Session {
	token = $state('');
	local = $state(true);
	user = $state('');
	admin = $state(false);
	password = $state(false);
	file = $state(false);
	/** Set once the stored session was checked (or there was none). */
	ready = $state(false);
	/** Called after the session ends because the broker rejected it. */
	onExpired: () => void = () => {};

	get signedIn() {
		return this.ready && !!this.user;
	}

	/** Restore the tab's session, if any. */
	async restore() {
		const saved = read<{ token: string; local: boolean }>(KEY);
		if (saved?.token) {
			this.token = saved.token;
			this.local = saved.local !== false;
			try {
				await this.refresh();
			} catch {
				this.clear();
			}
		}
		this.ready = true;
	}

	async signInWithPassword(username: string, password: string) {
		const r = await post<{ session: string }>('/auth/login', { username, password });
		await this.begin(r.session, true);
	}

	/** Sign in with a human token (accounts file, database, or an external access token). */
	async signInWithToken(token: string) {
		const s = await post<{ local: boolean; session?: string }>('/oauth/session', {}, token);
		await this.begin(s.local && s.session ? s.session : token, s.local);
	}

	/** Adopt a session returned by setup, activation or a password change. */
	async begin(token: string, local = true) {
		this.token = token;
		this.local = local;
		try {
			await this.refresh();
		} catch (e) {
			this.clear();
			throw e;
		}
		write(KEY, { token, local });
		this.ready = true;
	}

	async refresh() {
		const list = await post<{ user: string; human: boolean }>('/v1/list', {}, this.token);
		if (!list.human) throw new Error('That is an agent token. Sign in with a human token.');
		if (this.local) {
			const me = await post<Me>('/v1/me', {}, this.token);
			this.admin = me.admin;
			this.password = me.password;
			this.file = me.file;
		}
		this.user = list.user;
	}

	/** Call a REST operation (`list`, `users`, ...) or a console OAuth route (`oauth/grants`). */
	async call<T>(op: string, data: Record<string, unknown> = {}): Promise<T> {
		try {
			return await post<T>(op.startsWith('oauth/') ? `/${op}` : `/v1/${op}`, data, this.token);
		} catch (e) {
			if (e instanceof ApiError && e.status === 401) {
				this.clear();
				this.onExpired();
			}
			throw e;
		}
	}

	async signOut() {
		try {
			if (this.local) await post('/oauth/logout', {}, this.token);
		} finally {
			this.clear();
		}
	}

	clear() {
		write(KEY, null);
		this.token = this.user = '';
		this.admin = this.password = this.file = false;
	}
}

export const session = new Session();
