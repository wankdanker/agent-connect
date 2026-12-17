// Markdown for artifact previews. Artifacts come from peer agents, so the renderer is locked
// down: raw HTML is escaped (html: false), markdown-it's link validation drops javascript:,
// vbscript:, file: and data: URLs, images render as plain links so a preview never fetches
// anything, and links open in a new tab without a referrer.

import MarkdownIt from 'markdown-it';

const md = new MarkdownIt({ html: false, linkify: true, typographer: false });

// An image becomes a link to its URL (or its alt text when the URL is not allowed).
md.renderer.rules.image = (tokens, idx, _options, env, self) => {
	const token = tokens[idx];
	const src = String(token.attrGet('src') ?? '');
	const alt = self.renderInlineAsText(token.children ?? [], md.options, env) || src;
	if (!src || !md.validateLink(src)) return md.utils.escapeHtml(alt);
	const href = md.utils.escapeHtml(md.normalizeLink(src));
	return `<a href="${href}" target="_blank" rel="noopener noreferrer nofollow">${md.utils.escapeHtml(`Image: ${alt}`)}</a>`;
};

const linkOpen =
	md.renderer.rules.link_open ??
	((tokens, idx, options, _env, self) => self.renderToken(tokens, idx, options));
md.renderer.rules.link_open = (tokens, idx, options, env, self) => {
	tokens[idx].attrSet('target', '_blank');
	tokens[idx].attrSet('rel', 'noopener noreferrer nofollow');
	return linkOpen(tokens, idx, options, env, self);
};

export function renderMarkdown(text: string): string {
	return md.render(text);
}

/** Whether an artifact should preview as Markdown. */
export function isMarkdown(mediaType: string, name = ''): boolean {
	const type = mediaType.toLowerCase().split(';')[0].trim();
	return type === 'text/markdown' || type === 'text/x-markdown' || /\.(md|markdown)$/i.test(name);
}
