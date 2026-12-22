import { cleanup, fireEvent, render, screen, within } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import Dashboard from './Dashboard.svelte';
import { FakeSocket, fetchMock, installFakes, removeFakes } from './testing';

beforeEach(installFakes);
afterEach(() => {
	cleanup();
	removeFakes();
});

const paris = { latitude: 48.8566, longitude: 2.3522, timeZone: 'Europe/Paris' };

async function serverShows(place: object | null) {
	FakeSocket.latest.onmessage!({ data: JSON.stringify({ devices: [], automations: [], scenes: [], place }) });
	await tick();
}

const section = () => within(screen.getByRole('region', { name: 'Location' }));
const field = (name: string) => section().getByRole<HTMLInputElement>('spinbutton', { name });
const timeZone = () => section().getByRole<HTMLInputElement>('textbox', { name: 'Time zone' });
const save = () => section().getByRole<HTMLButtonElement>('button', { name: 'Save location' });

test('the location starts empty, in the time zone of the browser', async () => {
	render(Dashboard);
	await serverShows(null);

	expect(section().getByText('Not set yet: sunrise and sunset need it.')).toBeTruthy();
	expect(field('Latitude').value).toBe('');
	expect(field('Longitude').value).toBe('');
	expect(timeZone().value).toBe(Intl.DateTimeFormat().resolvedOptions().timeZone);
});

test('setting the location sends it, and shows it once the server says so', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(paris)));
	render(Dashboard);
	await serverShows(null);

	await fireEvent.input(field('Latitude'), { target: { value: '48.8566' } });
	await fireEvent.input(field('Longitude'), { target: { value: '2.3522' } });
	await fireEvent.input(timeZone(), { target: { value: 'Europe/Paris' } });
	await fireEvent.click(save());

	expect(fetchMock.mock.lastCall![0]).toBe('/api/place');
	expect(JSON.parse(String(fetchMock.mock.lastCall![1]!.body))).toEqual(paris);
	await serverShows(paris);
	expect(section().getByText('48.8566, 2.3522 in Europe/Paris')).toBeTruthy();
	expect(field('Latitude').value).toBe('48.8566');
	expect(field('Longitude').value).toBe('2.3522');
	expect(timeZone().value).toBe('Europe/Paris');
});

test('a refused location is reported', async () => {
	fetchMock.mockResolvedValueOnce(new Response('{"message":"Unknown time zone Mars"}', { status: 422 }));
	render(Dashboard);
	await serverShows(paris);

	const pageWouldReload = await fireEvent.submit(save().form!);

	expect(pageWouldReload).toBe(false);
	const alert = await vi.waitFor(() => screen.getByRole('alert'));
	expect(alert.textContent).toBe('Unknown time zone Mars');
	fetchMock.mockResolvedValueOnce(new Response(JSON.stringify(paris)));
	await fireEvent.click(save());
	expect(screen.queryByRole('alert')).toBeNull();
});

test('the location cannot be set while disconnected', async () => {
	render(Dashboard);
	await serverShows(paris);
	expect(save().disabled).toBe(false);

	FakeSocket.latest.onclose!({ reason: '' });
	await tick();

	expect(save().disabled).toBe(true);
});
