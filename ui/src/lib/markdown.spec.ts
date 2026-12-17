import { describe, expect, it } from 'vitest';
import { isMarkdown, renderMarkdown } from './markdown.js';

describe('renderMarkdown', () => {
	it('renders common Markdown', () => {
		const html = renderMarkdown('# Plan\n\n- **one**\n- `two`\n\n| a | b |\n|---|---|\n| 1 | 2 |');
		expect(html).toContain('<h1>Plan</h1>');
		expect(html).toContain('<strong>one</strong>');
		expect(html).toContain('<code>two</code>');
		expect(html).toContain('<table>');
	});

	it('escapes raw HTML', () => {
		const html = renderMarkdown('<script>alert(1)</script>\n\n<img src=x onerror=alert(1)>');
		expect(html).not.toContain('<script');
		expect(html).not.toContain('<img');
		expect(html).toContain('&lt;script&gt;');
	});

	it('drops dangerous links and opens the rest in a new tab', () => {
		const html = renderMarkdown('[bad](javascript:alert(1)) [good](https://example.org)');
		expect(html).not.toMatch(/href="javascript/i);
		expect(html).toContain(
			'<a href="https://example.org" target="_blank" rel="noopener noreferrer nofollow">good</a>'
		);
	});

	it('never loads images', () => {
		const html = renderMarkdown('![chart](https://example.org/x.png) ![x](javascript:alert(1))');
		expect(html).not.toContain('<img');
		expect(html).toContain('Image: chart');
		expect(html).not.toMatch(/href="javascript/i);
	});
});

describe('isMarkdown', () => {
	it('detects by media type or file name', () => {
		expect(isMarkdown('text/markdown')).toBe(true);
		expect(isMarkdown('text/markdown; charset=utf-8')).toBe(true);
		expect(isMarkdown('text/plain', 'NOTES.md')).toBe(true);
		expect(isMarkdown('application/json', 'data.json')).toBe(false);
	});
});
