// The signed-in user's meetings, shared by the sidebar and pages, refreshed while visible.

import { session } from './session.svelte.js';
import type { Meeting } from './types.js';

class Meetings {
	list = $state<Meeting[]>([]);
	loaded = $state(false);

	async refresh() {
		const r = await session.call<{ meetings: Meeting[] }>('list');
		this.list = r.meetings;
		this.loaded = true;
	}

	find(id: string) {
		return this.list.find((m) => m.meeting_id === id);
	}

	reset() {
		this.list = [];
		this.loaded = false;
	}
}

export const meetings = new Meetings();
