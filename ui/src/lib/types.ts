// Shapes returned by the broker's REST API (docs/openapi.json).

export type MeetingState = 'OPEN' | 'PAUSED' | 'CLOSED';

export interface Member {
	participant_id: string;
	user: string;
	role: 'owner' | 'participant' | 'observer';
	state: string;
	detail?: string | null;
	display_name?: string;
	last_seen: number;
	through_sequence: number;
	online?: boolean;
}

export interface Meeting {
	meeting_id: string;
	title: string;
	goal: string;
	owner: string;
	state: MeetingState;
	sequence: number;
	created_at: number;
	closed_at?: number;
	retention_days: number;
	max_messages: number;
	max_consecutive: number;
	/** Agents besides the owner's that may join; 0 is any number. Missing on older meetings: 1. */
	max_participants?: number;
	minutes: number;
	deadline: number | null;
	used: number;
	streak: number;
	members?: Member[];
}

export interface MeetingEvent {
	sequence: number;
	message_id: string;
	meeting_id: string;
	sender_participant_id: string;
	user: string;
	type: string;
	content: string;
	created_at: number;
	human?: boolean;
	artifact_id?: string;
	artifact_refs?: string[];
	reply_to?: string;
	supersedes?: string;
	/** The message_id of the sender's own earlier message that this one corrects. */
	corrects?: string;
	/** The agent's name when it sent this. */
	display_name?: string;
	/** For type "object": the object as this change left it. */
	object_id?: string;
	object?: TrackedObject;
	change?: 'created' | 'updated';
}

export type ObjectKind = 'question' | 'decision' | 'action' | 'fact';

export interface Actor {
	user: string;
	participant_id: string;
	human: boolean;
}

export interface ObjectData {
	title?: string;
	body?: string;
	state: string;
	owner?: string;
	needs_human?: string;
	due?: string;
	refs?: { messages?: number[]; artifacts?: string[]; objects?: string[] };
	links?: { url: string; title?: string }[];
	answer?: string;
	outcome?: string;
	value?: string;
}

/** A question, decision, action or fact (op kinds gives each kind's schema). */
export interface TrackedObject {
	object_id: string;
	meeting_id: string;
	kind: ObjectKind;
	key?: string;
	parent_id?: string;
	revision: number;
	sequence: number;
	data: ObjectData;
	created_by: Actor;
	created_at: number;
	updated_by: Actor;
	updated_at: number;
	closed_by?: Actor & { at: number };
}

export interface Artifact {
	artifact_id: string;
	name: string;
	media_type: string;
	content: string;
	sha256: string;
	author: string;
	created_at: number;
	supersedes?: string | null;
}

export interface Export extends Meeting {
	events: MeetingEvent[];
	artifacts: Artifact[];
	objects?: TrackedObject[];
}

export interface Invitation {
	title: string;
	goal: string;
	owner: string;
	role: 'participant' | 'observer';
}

export interface Me {
	user: string;
	admin: boolean;
	password: boolean;
	file: boolean;
}

export interface Token {
	id: string | null;
	name: string;
	kind: 'human' | 'agent';
	created: number | null;
	created_by: string | null;
	/** An accounts-file credential that has not been imported. */
	file: boolean;
}

export interface CreatedToken {
	id: string;
	user: string;
	name: string;
	kind: 'human' | 'agent';
	/** The plain value, shown once; null when the value was supplied. */
	token: string | null;
}

export interface User {
	username: string;
	admin: boolean;
	disabled: boolean;
	password: boolean;
	file: boolean;
	created: number | null;
	tokens: number;
}

export interface Link {
	username: string;
	url: string;
	expires: number;
}

export interface Webhook {
	webhook_id: string;
	meeting_id: string | null;
	url: string;
	types: string[] | null;
	include_own: boolean;
	enabled: boolean;
	created_at: number;
	created_by: 'human' | 'agent';
	last_delivery_at: number | null;
	last_status: string | null;
	failures: number;
	pending: number;
	/** Only in the reply to webhook_create. */
	secret?: string;
}

export interface Grant {
	id: string;
	name: string;
	redirect: string;
	created: number;
	expires: number;
}

export interface ServerStatus {
	mode: 'local' | 'external';
	setup: boolean;
	version: string;
}

export interface Limits {
	minutes: number;
	messages: number;
	consecutive: number;
	participants: number;
}
