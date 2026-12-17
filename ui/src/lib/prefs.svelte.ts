// View choices remembered in this browser (localStorage), shared by every meeting.

const KEY = 'agent-connect.prefs';

export type Sort = 'oldest' | 'newest';
export type Tab = 'Activity' | 'Items' | 'Decisions' | 'Facts' | 'Artifacts';
export const TABS: Tab[] = ['Activity', 'Items', 'Decisions', 'Facts', 'Artifacts'];

interface Prefs {
	sort: Sort;
	tab: Tab;
	/** Show the goal, budget and members above the activity. */
	details: boolean;
	/** In Items: only what is still open, or everything. */
	items: 'open' | 'all';
}

const DEFAULTS: Prefs = { sort: 'oldest', tab: 'Activity', details: true, items: 'open' };

function load(): Prefs {
	try {
		const saved = JSON.parse(localStorage.getItem(KEY) ?? '{}') as Partial<Prefs>;
		return {
			sort: saved.sort === 'newest' ? 'newest' : 'oldest',
			tab: saved.tab && TABS.includes(saved.tab) ? saved.tab : 'Activity',
			details: saved.details !== false,
			items: saved.items === 'all' ? 'all' : 'open'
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

const WIDTH = 'agent-connect.artifact-width';

/** The side panel's remembered width in pixels. */
export function panelWidth(): number {
	try {
		return Math.max(360, Number(localStorage.getItem(WIDTH)) || 560);
	} catch {
		return 560;
	}
}

export function savePanelWidth(width: number) {
	try {
		localStorage.setItem(WIDTH, String(Math.round(width)));
	} catch {
		/* Storage can be disabled. */
	}
}
