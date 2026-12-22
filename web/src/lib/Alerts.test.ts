import { cleanup, fireEvent, render, screen, within } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, beforeEach, expect, test } from 'vitest';
import Dashboard from './Dashboard.svelte';
import { FakeSocket, fetchMock, installFakes, removeFakes } from './testing';

beforeEach(installFakes);
afterEach(() => {
	cleanup();
	removeFakes();
});

async function serverShows(alerts: boolean) {
	FakeSocket.latest.onmessage!({ data: JSON.stringify({ devices: [], automations: [], scenes: [], place: null, alerts }) });
	await tick();
}

const section = () => within(screen.getByRole('region', { name: 'Alerts' }));
const testButton = () => section().getByRole<HTMLButtonElement>('button', { name: 'Send a test alert' });

test('a home without alerts says they are to be set up', async () => {
	render(Dashboard);
	await serverShows(false);
	expect(section().getByText(/^Not set up yet/)).toBeTruthy();
	expect(section().queryByRole('button')).toBeNull();
});

test('a test alert can be sent to the phones', async () => {
	render(Dashboard);
	await serverShows(true);
	expect(section().getByText('Automations can send alerts to the phones of the home.')).toBeTruthy();
	expect(section().queryByRole('status')).toBeNull();

	fetchMock.mockResolvedValue(new Response(null, { status: 204 }));
	await fireEvent.click(testButton());
	expect(await section().findByRole('status')).toBeTruthy();
	expect(fetchMock.mock.lastCall![0]).toBe('/api/alerts/test');
	expect(fetchMock.mock.lastCall![1]!.method).toBe('POST');
});

test('a test alert that fails says why, until another is sent', async () => {
	render(Dashboard);
	await serverShows(true);
	fetchMock.mockResolvedValueOnce(new Response(null, { status: 204 }));
	await fireEvent.click(testButton());
	await section().findByRole('status');

	const message = 'The alert was not sent: the phone is off';
	fetchMock.mockResolvedValueOnce(new Response(JSON.stringify({ message }), { status: 502 }));
	await fireEvent.click(testButton());
	expect((await screen.findByRole('alert')).textContent).toBe(message);
	expect(section().queryByRole('status')).toBeNull();

	fetchMock.mockReturnValueOnce(new Promise(() => {}));
	await fireEvent.click(testButton());
	expect(screen.queryByRole('alert')).toBeNull();
});

test('a test alert that fails without a reason says so', async () => {
	render(Dashboard);
	await serverShows(true);
	fetchMock.mockResolvedValueOnce(new Response('', { status: 500 }));
	await fireEvent.click(testButton());
	expect((await screen.findByRole('alert')).textContent).toBe('Sending the test alert failed');
});

test('a test alert waits for the connection', async () => {
	render(Dashboard);
	await serverShows(true);
	expect(testButton().disabled).toBe(false);
	FakeSocket.latest.onclose!({ reason: '' });
	await tick();
	expect(testButton().disabled).toBe(true);
});
