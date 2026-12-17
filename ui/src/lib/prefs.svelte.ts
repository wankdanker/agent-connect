// View choices remembered in this browser (localStorage), shared by every meeting.

const KEY = 'agent-connect.prefs';

export type Sort = 'oldest' | 'newest';
export type Tab = 'Activity' | 'Decisions' | 'Artifacts';

interface Prefs {
	sort: Sort;
	tab: Tab;
	/** Show the goal, budget and members above the activity. */
	details: boolean;
}

const DEFAULTS: Prefs = { sort: 'oldest', tab: 'Activity', details: true };

function load(): Prefs {
	try {
		const saved = JSON.parse(localStorage.getItem(KEY) ?? '{}') as Partial<Prefs>;
		return {
			sort: saved.sort === 'newest' ? 'newest' : 'oldest',
			tab: saved.tab === 'Decisions' || saved.tab === 'Artifacts' ? saved.tab : 'Activity',
			details: saved.details !== false
		};
	} catch {
		return { ...DEFAULTS };
	}
}

export const prefs = $state<Prefs>(load());

/** Change a choice and remember it. */
export function setPref<K extends keyof Prefs>(key: K, value: Prefs[K]) {
	prefs[key] = value;
	try {
		localStorage.setItem(KEY, JSON.stringify(prefs));
	} catch {
		/* Storage can be disabled. */
	}
}
