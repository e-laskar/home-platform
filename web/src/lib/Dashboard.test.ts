import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import Dashboard from './Dashboard.svelte';
import { FakeSocket, fetchMock, installFakes, removeFakes } from './testing';

beforeEach(installFakes);
afterEach(() => {
	cleanup();
	removeFakes();
});

async function serverSays(on: boolean) {
	const data = JSON.stringify([{ id: 'kitchen', name: 'Kitchen', on, reportedAt: 0 }]);
	FakeSocket.latest.onmessage!({ data });
	await tick();
}

const kitchen = () => screen.getByRole<HTMLButtonElement>('switch', { name: 'Kitchen' });

function expectShownAs(state: 'On' | 'Off') {
	expect(kitchen().getAttribute('aria-checked')).toBe(String(state === 'On'));
	expect(screen.getByText(state)).toBeTruthy();
}

function expectBusy(busy: boolean) {
	expect(kitchen().getAttribute('aria-busy')).toBe(String(busy));
	expect(kitchen().disabled).toBe(busy);
}

const sentCommand = () => fetchMock.mock.lastCall![1]!.body;

test('it says it is connecting until the first update', async () => {
	render(Dashboard);
	expect(screen.getByText('Connecting…')).toBeTruthy();
	expect(screen.queryByRole('alert')).toBeNull();

	await serverSays(false);

	expect(screen.queryByText('Connecting…')).toBeNull();
});

test('turning on a light shows it as on only once the server confirms', async () => {
	fetchMock.mockResolvedValue(new Response('{}'));
	render(Dashboard);
	await serverSays(false);

	await fireEvent.click(kitchen());

	expect(fetchMock.mock.lastCall![0]).toBe('/api/devices/kitchen/commands');
	expect(sentCommand()).toBe('{"type":"turn_on"}');
	expectShownAs('Off');
	await serverSays(true);
	expectShownAs('On');
});

test('a light that is on can be turned off', async () => {
	fetchMock.mockResolvedValue(new Response('{}'));
	render(Dashboard);
	await serverSays(true);

	await fireEvent.click(kitchen());

	expect(sentCommand()).toBe('{"type":"turn_off"}');
});

test('the switch cannot be used again until the command is answered', async () => {
	let answer!: (response: Response) => void;
	fetchMock.mockReturnValue(new Promise((resolve) => (answer = resolve)));
	render(Dashboard);
	await serverSays(false);
	expectBusy(false);

	await fireEvent.click(kitchen());
	expectBusy(true);

	answer(new Response('{}'));
	await vi.waitFor(() => expectBusy(false));
});

test('a change made elsewhere appears without a refresh', async () => {
	render(Dashboard);
	await serverSays(false);
	expectShownAs('Off');

	await serverSays(true);

	expectShownAs('On');
});

test('a light that does not respond is reported and still shown as off', async () => {
	const body = '{"message":"Kitchen did not respond"}';
	fetchMock.mockResolvedValueOnce(new Response(body, { status: 504 }));
	render(Dashboard);
	await serverSays(false);

	await fireEvent.click(kitchen());

	const alert = await vi.waitFor(() => screen.getByRole('alert'));
	expect(alert.textContent).toBe('Kitchen did not respond');
	expectShownAs('Off');
	expectBusy(false);

	fetchMock.mockResolvedValueOnce(new Response('{}'));
	await fireEvent.click(kitchen());
	expect(screen.queryByRole('alert')).toBeNull();
});

test('a lost connection is announced and then recovered', async () => {
	render(Dashboard);
	await serverSays(false);
	expect(screen.queryByText(/Connection lost/)).toBeNull();

	FakeSocket.latest.onclose!();
	await tick();
	expect(screen.getByText(/Connection lost/)).toBeTruthy();
	expect(kitchen().disabled).toBe(true);

	vi.advanceTimersByTime(1000);
	await serverSays(true);
	expect(screen.queryByText(/Connection lost/)).toBeNull();
	expect(kitchen().disabled).toBe(false);
	expectShownAs('On');
});
