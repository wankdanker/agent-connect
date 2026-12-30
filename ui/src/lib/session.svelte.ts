// The console session, stored under `agent-connect.console` (the key and shape earlier consoles
// used, so a reload after an upgrade stays signed in).
//
// Locally the bearer is a 12-hour `acs_` session from a password or token sign-in. It is kept in
// localStorage, so every tab of this browser shares it until it expires or someone signs out.
// With an external issuer the bearer is the pasted access token itself; that stays in this
// tab's sessionStorage, because its lifetime is the provider's and the broker cannot revoke it.

import { ApiError, post } from './api.js';
import type { Me } from './types.js';

const KEY = 'agent-connect.console';
const RETURN = 'agent-connect.return';

type Saved = { token: string; local: boolean };

function parse<T>(raw: string | null): T | null {
	try {
		return JSON.parse(raw ?? 'null') as T | null;
	} catch {
		return null;
	}
}

function read<T>(key: string, store: () => Storage = () => sessionStorage): T | null {
	try {
		return parse<T>(store().getItem(key));
	} catch {
		return null;
	}
}

function write(key: string, value: unknown, store: () => Storage = () => sessionStorage) {
	try {
		if (value === null) store().removeItem(key);
		else store().setItem(key, JSON.stringify(value));
	} catch {
		/* Storage can be disabled by the browser. */
	}
}

const shared = () => localStorage;

/** The saved session: the browser-wide one, else one this tab kept (external issuer, or a
 * session from a console before sessions were shared between tabs). */
function load(): Saved | null {
	return read<Saved>(KEY, shared) ?? read<Saved>(KEY);
}

/** Store the session where it belongs and remove it elsewhere. Writes only what changed: every
 * write to the shared store reaches the other tabs. */
function save(value: Saved | null) {
	const here = value?.local ? shared : () => sessionStorage;
	const there = value?.local ? () => sessionStorage : shared;
	if (read<Saved>(KEY, there)) write(KEY, null, there);
	const now = read<Saved>(KEY, here);
	if (value ? now?.token !== value.token || now.local !== value.local : now)
		write(KEY, value, here);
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

	/** Restore the saved session, if any. */
	async restore() {
		const saved = load();
		if (saved?.token) {
			this.token = saved.token;
			this.local = saved.local !== false;
			try {
				await this.refresh();
				// Move a tab-only local session from an earlier console to the shared store.
				save({ token: this.token, local: this.local });
			} catch (e) {
				// Other tabs share this session: keep it when the broker was only unreachable.
				if (e instanceof ApiError && (e.status === 0 || e.status >= 500)) this.token = '';
				else this.clear();
			}
		}
		this.ready = true;
	}

	/** Follow sign-in and sign-out in this browser's other tabs. `signedOut` runs when another
	 * tab ended the shared session; a different session there reloads this tab. */
	follow(signedOut: () => void) {
		const onStorage = (e: StorageEvent) => {
			if (e.storageArea !== localStorage || (e.key !== KEY && e.key !== null)) return;
			const next = parse<Saved>(e.newValue)?.token ?? '';
			if (next === this.token) return;
			if (!next) {
				if (this.local && this.token) {
					this.forget();
					signedOut();
				}
			} else if (this.local || !this.token) {
				location.reload();
			}
		};
		window.addEventListener('storage', onStorage);
		return () => window.removeEventListener('storage', onStorage);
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
			// A failed sign-in leaves the session other tabs share alone.
			this.forget();
			throw e;
		}
		save({ token, local });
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
		save(null);
		this.forget();
	}

	/** Drop the session in this tab only. */
	forget() {
		this.token = this.user = '';
		this.admin = this.password = this.file = false;
	}
}

export const session = new Session();
