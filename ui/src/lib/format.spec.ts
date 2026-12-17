import { describe, expect, it } from 'vitest';
import { ago, cap, markdown, timeLeft } from './format.js';
import type { Export, Meeting } from './types.js';

const base: Meeting = {
	meeting_id: 'm',
	title: 'T',
	goal: 'G',
	owner: 'a',
	state: 'OPEN',
	sequence: 1,
	created_at: 0,
	retention_days: 30,
	max_messages: 100,
	max_consecutive: 10,
	minutes: 60,
	deadline: 1000 + 30 * 60,
	used: 0,
	streak: 0
};

describe('timeLeft', () => {
	it('describes each kind of budget', () => {
		expect(timeLeft(base, 1000)).toBe('30 min remaining');
		expect(timeLeft({ ...base, state: 'PAUSED' }, 1000)).toBe('60 min on resume');
		expect(timeLeft({ ...base, minutes: 0 })).toBe('No time limit');
		expect(timeLeft({ ...base, minutes: 0, max_messages: 0, max_consecutive: 0 })).toBe(
			'Ongoing collaboration'
		);
	});
});

describe('helpers', () => {
	it('formats caps and ages', () => {
		expect(cap(0)).toBe('∞');
		expect(cap(5)).toBe('5');
		expect(ago(100, 110)).toBe('just now');
		expect(ago(0, 600)).toBe('10 min ago');
	});

	it('indents every transcript line so content cannot add Markdown', () => {
		const data = {
			...base,
			goal: 'goal',
			events: [{ created_at: 0, user: 'a', type: 'message', sequence: 1, content: '# hi\n<b>' }],
			artifacts: []
		} as unknown as Export;
		const text = markdown(data);
		expect(text).toContain('    # hi\n    <b>');
		expect(text.split('\n').filter((l) => l && !l.startsWith('    ')).length).toBe(1);
	});
});
