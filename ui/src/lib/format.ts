// Formatting helpers shared by pages.

import type { Export, Meeting } from './types.js';

export function dateTime(seconds: number | null | undefined): string {
	return seconds ? new Date(seconds * 1000).toLocaleString() : '—';
}

/** "just now", "5 min ago", "3 h ago", or a date. */
export function ago(seconds: number, now = Date.now() / 1000): string {
	const d = Math.max(0, now - seconds);
	if (d < 45) return 'just now';
	if (d < 3600) return `${Math.round(d / 60)} min ago`;
	if (d < 86400) return `${Math.round(d / 3600)} h ago`;
	return new Date(seconds * 1000).toLocaleDateString();
}

/** A limit value, with 0 meaning unlimited. */
export function cap(n: number): string {
	return n === 0 ? '∞' : String(n);
}

/** The meeting's time budget in words. */
export function timeLeft(m: Meeting, now = Date.now() / 1000): string {
	if (m.minutes === 0 && m.max_messages === 0 && m.max_consecutive === 0)
		return 'Ongoing collaboration';
	if (m.minutes === 0) return 'No time limit';
	if (m.state === 'PAUSED') return `${m.minutes} min on resume`;
	return `${Math.max(0, Math.ceil(((m.deadline ?? now) - now) / 60))} min remaining`;
}

/** A Markdown transcript, every entry indented as a code block so peer text cannot inject markup. */
export function markdown(data: Export): string {
	const block = (s: string) =>
		s
			.split('\n')
			.map((l) => '    ' + l)
			.join('\n');
	return (
		'# Agent Connect transcript\n\n' +
		[
			data.title,
			data.goal,
			...data.events.map(
				(e) =>
					`${new Date(e.created_at * 1000).toISOString()} · ${e.user || 'system'} · ${e.type} #${e.sequence}\n${e.content}`
			),
			...data.artifacts.map((x) => `${x.name} · ${x.author} · ${x.sha256}\n${x.content}`),
			...(data.objects ?? []).map(
				(o) =>
					`${o.kind} ${o.key ?? o.data.title ?? ''} · ${o.data.state} · revision ${o.revision}\n${JSON.stringify(o.data, null, 2)}`
			)
		]
			.map(block)
			.join('\n\n')
	);
}

export function download(name: string, text: string) {
	const a = document.createElement('a');
	a.href = URL.createObjectURL(new Blob([text], { type: 'text/plain' }));
	a.download = name;
	a.click();
	setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}

export function initials(name: string): string {
	return (name.trim()[0] ?? '?').toUpperCase();
}

/** An ISO 8601 timestamp for <time datetime>. */
export function iso(seconds: number): string {
	return new Date(seconds * 1000).toISOString();
}

const STAMP = new Intl.DateTimeFormat(undefined, {
	month: 'short',
	day: 'numeric',
	hour: '2-digit',
	minute: '2-digit',
	second: '2-digit'
});

/** A compact local date and time, such as "Dec 17, 14:05:32". */
export function stamp(seconds: number): string {
	return STAMP.format(new Date(seconds * 1000));
}
