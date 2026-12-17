import { readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { expect, type Page } from '@playwright/test';

/** The broker's working directory, written by tests/broker.mjs. */
export function brokerDir() {
	return readFileSync(join(tmpdir(), 'agent-connect-e2e.dir'), 'utf8').trim();
}

/** The one-time setup link from the server log. */
export function setupLink() {
	const log = readFileSync(join(brokerDir(), 'server.log'), 'utf8');
	const m = log.match(/https?:\/\/\S+\/setup#code=setup_[0-9a-f]+/g);
	if (!m) throw new Error('No setup link in the server log');
	return m.at(-1)!;
}

export async function signInWithToken(page: Page, token: string) {
	await page.getByRole('tab', { name: 'Access token' }).click();
	await page.getByLabel('Human access token').fill(token);
	await page.getByRole('button', { name: 'Sign in', exact: true }).click();
	await expect(page).not.toHaveURL(/\/login$/);
}

export async function signInWithPassword(page: Page, username: string, password: string) {
	await page.getByRole('tab', { name: 'Password' }).click();
	await page.getByLabel('Username').fill(username);
	await page.getByLabel('Password', { exact: true }).fill(password);
	await page.getByRole('button', { name: 'Sign in', exact: true }).click();
	await expect(page).not.toHaveURL(/\/login$/);
}

export function errors(page: Page) {
	const list: string[] = [];
	page.on('pageerror', (e) => list.push(e.message));
	return list;
}
