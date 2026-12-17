// Console-wide dialogs that any page can open.

class Dialogs {
	newMeeting = $state(false);
	guide = $state(false);
}

export const dialogs = new Dialogs();

export type Theme = 'auto' | 'light' | 'dark';

export function readTheme(): Theme {
	try {
		const t = localStorage.getItem('agent-connect.theme');
		return t === 'light' || t === 'dark' ? t : 'auto';
	} catch {
		return 'auto';
	}
}

export function applyTheme(theme: Theme) {
	try {
		if (theme === 'auto') {
			localStorage.removeItem('agent-connect.theme');
			delete document.documentElement.dataset.theme;
		} else {
			localStorage.setItem('agent-connect.theme', theme);
			document.documentElement.dataset.theme = theme;
		}
	} catch {
		/* Storage can be disabled. */
	}
}

/** The chosen theme, shared by the sidebar toggle and the account page. */
export const theme = $state<{ value: Theme }>({ value: readTheme() });

export function setTheme(t: Theme) {
	theme.value = t;
	applyTheme(t);
}
