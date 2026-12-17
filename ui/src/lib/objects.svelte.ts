// Tracked objects (questions, decisions, actions, facts). The broker defines each kind's
// schema and states (op `kinds`); the console rebuilds every object and its history from the
// meeting's events, since each change is an event carrying the object as it became.

import { session } from './session.svelte.js';
import type { MeetingEvent, ObjectKind, TrackedObject } from './types.js';

export interface KindInfo {
	kind: ObjectKind;
	label: string;
	description: string;
	states: string[];
	closed_states: string[];
	keyed: boolean;
	schema: Record<string, unknown>;
}

class Kinds {
	list = $state<KindInfo[]>([]);
	#loading: Promise<void> | null = null;

	load() {
		this.#loading ??= session
			.call<{ kinds: KindInfo[] }>('kinds')
			.then((r) => {
				this.list = r.kinds;
			})
			.catch(() => {
				this.#loading = null;
			});
		return this.#loading;
	}

	get(kind: string) {
		return this.list.find((k) => k.kind === kind);
	}
}

export const kinds = new Kinds();

/** Whether the object is in one of its kind's closing states. */
export function isClosed(o: TrackedObject): boolean {
	const k = kinds.get(o.kind);
	return k
		? k.closed_states.includes(o.data.state)
		: ['answered', 'decided', 'rejected', 'done', 'dropped', 'retired'].includes(o.data.state);
}

/** The badge colour for a state. */
export function stateTone(state: string): string {
	if (['answered', 'decided', 'done', 'current'].includes(state)) return 'ok';
	if (state === 'blocked' || state === 'rejected') return 'bad';
	if (['open', 'proposed', 'in_progress'].includes(state)) return 'warn';
	return '';
}

export function label(o: TrackedObject): string {
	return o.data.title ?? o.key ?? o.kind;
}

export function stateLabel(state: string): string {
	return state.replaceAll('_', ' ');
}

/** The latest version of every object, and each object's change events, oldest first. */
export function collect(events: MeetingEvent[]) {
	const objects = new Map<string, TrackedObject>();
	const history = new Map<string, MeetingEvent[]>();
	for (const e of events) {
		if (e.type !== 'object' || !e.object || !e.object_id) continue;
		objects.set(e.object_id, e.object);
		const list = history.get(e.object_id);
		if (list) list.push(e);
		else history.set(e.object_id, [e]);
	}
	return { objects, history };
}
