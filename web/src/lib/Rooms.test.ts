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

const plug = (name: string, room?: string) => ({
	id: name.toLowerCase(),
	name,
	room,
	kind: 'plug',
	on: false,
	reportedAt: 0
});

async function serverShows(...devices: object[]) {
	FakeSocket.latest.onmessage!({ data: JSON.stringify({ devices, automations: [], scenes: [], place: null, alerts: false }) });
	await tick();
}

const button = (name: string) => screen.getByRole<HTMLButtonElement>('button', { name });
const roomField = (device: string) => screen.queryByRole<HTMLInputElement>('combobox', { name: `Room of ${device}` });
const headings = () => screen.queryAllByRole('heading', { level: 2 }).map((heading) => heading.textContent);
const namesIn = (room: string) =>
	within(screen.getByRole('region', { name: room }))
		.getAllByRole('switch')
		.map((device) => device.getAttribute('aria-labelledby'));
const sent = () => {
	const [path, request] = fetchMock.mock.lastCall!;
	return [request!.method, path, JSON.parse(String(request!.body))];
};

async function move(device: string, room: string) {
	await fireEvent.click(button(`Move ${device} to a room`));
	await fireEvent.input(roomField(device)!, { target: { value: room } });
	await fireEvent.click(button('Save'));
}

test('devices are grouped by room in alphabetical order, those without a room last', async () => {
	render(Dashboard);
	await serverShows(plug('Fan'), plug('Kettle', 'Kitchen'), plug('Lamp', 'Attic'), plug('Oven', 'Kitchen'));

	expect(headings().slice(0, 3)).toEqual(['Attic', 'Kitchen', 'Other devices']);
	expect(namesIn('Attic')).toEqual(['name-lamp']);
	expect(namesIn('Kitchen')).toEqual(['name-kettle', 'name-oven']);
	expect(namesIn('Other devices')).toEqual(['name-fan']);
});

test('a home without rooms shows its devices without a heading', async () => {
	render(Dashboard);
	await serverShows(plug('Fan'));
	expect(headings()).not.toContain('Other devices');
	expect(namesIn('Devices')).toEqual(['name-fan']);

	await serverShows();
	expect(screen.getByText('No devices yet.')).toBeTruthy();
});

test('a home whose devices all have a room has no other devices', async () => {
	render(Dashboard);
	await serverShows(plug('Fan', 'Attic'));
	expect(headings()).toContain('Attic');
	expect(headings()).not.toContain('Other devices');
	expect(screen.queryByText('No devices yet.')).toBeNull();
});

test('moving a device to a room is sent, and shown only once the server says so', async () => {
	fetchMock.mockImplementation(async () => new Response(JSON.stringify(plug('Fan', 'Attic'))));
	render(Dashboard);
	await serverShows(plug('Fan'));
	expect(roomField('Fan')).toBeNull();

	await move('Fan', ' Attic ');

	expect(sent()).toEqual(['PUT', '/api/devices/fan/room', { room: 'Attic' }]);
	await vi.waitFor(() => expect(roomField('Fan')).toBeNull());
	expect(headings()).not.toContain('Attic');
	await serverShows(plug('Fan', 'Attic'));
	expect(namesIn('Attic')).toEqual(['name-fan']);
});

test('the rooms of the home are suggested, and the room of the device is filled in', async () => {
	render(Dashboard);
	await serverShows(plug('Fan', 'Kitchen'), plug('Lamp', 'Attic'), plug('Oven', 'Kitchen'));
	await fireEvent.click(button('Move Fan to a room'));

	expect(roomField('Fan')!.value).toBe('Kitchen');
	const suggested = document.getElementById(roomField('Fan')!.getAttribute('list')!)!;
	expect([...suggested.querySelectorAll('option')].map((option) => option.value)).toEqual(['Attic', 'Kitchen']);
});

test('an empty room takes the device out of its room', async () => {
	fetchMock.mockImplementation(async () => new Response(JSON.stringify(plug('Fan'))));
	render(Dashboard);
	await serverShows(plug('Fan', 'Attic'));
	await move('Fan', '  ');
	expect(sent()[2]).toEqual({ room: null });
});

test('a refused room is reported and can be corrected, and the next try clears the report', async () => {
	const refused = JSON.stringify({ message: 'A name must have between 1 and 40 characters' });
	fetchMock.mockImplementationOnce(async () => new Response(refused, { status: 422 }));
	render(Dashboard);
	await serverShows(plug('Fan'));
	await move('Fan', 'a'.repeat(41));
	await vi.waitFor(() =>
		expect(screen.getByRole('alert').textContent).toBe('A name must have between 1 and 40 characters')
	);
	expect(roomField('Fan')).toBeTruthy();

	fetchMock.mockImplementationOnce(async () => new Response('', { status: 500 }));
	await fireEvent.click(button('Save'));
	await vi.waitFor(() => expect(screen.getByRole('alert').textContent).toContain('The move failed'));

	fetchMock.mockImplementationOnce(async () => new Response(JSON.stringify(plug('Fan', 'Attic'))));
	await fireEvent.click(button('Save'));
	expect(screen.queryByRole('alert')).toBeNull();
});

test('cancelling a move sends nothing, and a device cannot be moved while disconnected', async () => {
	render(Dashboard);
	await serverShows(plug('Fan'));
	await fireEvent.click(button('Move Fan to a room'));
	expect(roomField('Fan')!.value).toBe('');
	await fireEvent.click(button('Cancel'));
	expect(roomField('Fan')).toBeNull();
	expect(fetchMock).not.toHaveBeenCalled();
	expect(button('Move Fan to a room').disabled).toBe(false);

	FakeSocket.latest.onclose!({ reason: '' });
	await tick();
	expect(button('Move Fan to a room').disabled).toBe(true);
});

test('saving a room does not reload the page', async () => {
	fetchMock.mockImplementation(async () => new Response(JSON.stringify(plug('Fan', 'Attic'))));
	render(Dashboard);
	await serverShows(plug('Fan', 'Attic'));
	await fireEvent.click(button('Move Fan to a room'));
	expect(await fireEvent.submit(roomField('Fan')!.form!)).toBe(false);
});

const lamp = (name: string, on: boolean, room?: string) => ({ ...plug(name, room), kind: 'light', brightness: null, on });
const turnOn = (room: string) => button(`Turn on the lights of ${room}`);
const turnOff = (room: string) => button(`Turn off the lights of ${room}`);

test('a room tells how many of its lights are on, whatever its plugs do', async () => {
	render(Dashboard);
	const attic = () => within(screen.getByRole('region', { name: 'Attic' }));
	const fan = { ...plug('Fan', 'Attic'), on: true };

	await serverShows(fan, lamp('Desk', false, 'Attic'), lamp('Bed', false, 'Attic'), lamp('Sink', true, 'Kitchen'));
	expect(attic().getByText('Lights off')).toBeTruthy();
	await serverShows(fan, lamp('Desk', true, 'Attic'), lamp('Bed', false, 'Attic'));
	expect(attic().getByText('1 of 2 lights on')).toBeTruthy();
	await serverShows({ ...fan, on: false }, lamp('Desk', true, 'Attic'), lamp('Bed', true, 'Attic'));
	expect(attic().getByText('Lights on')).toBeTruthy();
});

test('only a room with lights offers to turn them on or off', async () => {
	render(Dashboard);
	await serverShows(plug('Fan', 'Attic'), lamp('Desk', false));
	expect(headings().slice(0, 2)).toEqual(['Attic', 'Other devices']);
	expect(screen.queryAllByRole('button', { name: /the lights of/ })).toEqual([]);
});

test('the lights of a room are turned on and off together, one command at a time', async () => {
	let answer!: (response: Response) => void;
	fetchMock.mockImplementation(() => new Promise((resolve) => (answer = resolve)));
	render(Dashboard);
	await serverShows(lamp('Desk', false, 'Attic'), lamp('Bed', true, 'Attic'));
	const busy = () => turnOn('Attic').parentElement!.getAttribute('aria-busy');
	expect(busy()).toBe('false');

	await fireEvent.click(turnOn('Attic'));
	expect(sent()).toEqual(['POST', '/api/rooms/lights', { room: 'Attic', on: true }]);
	expect([busy(), turnOn('Attic').disabled, turnOff('Attic').disabled]).toEqual(['true', true, true]);
	expect(screen.getByText('1 of 2 lights on')).toBeTruthy();

	answer(new Response(null, { status: 204 }));
	await vi.waitFor(() => expect(busy()).toBe('false'));
	await fireEvent.click(turnOff('Attic'));
	expect(sent()[2]).toEqual({ room: 'Attic', on: false });
});

test('a light of the room that fails is reported until the next try', async () => {
	const silent = JSON.stringify({ message: 'Desk did not respond' });
	fetchMock.mockImplementationOnce(async () => new Response(silent, { status: 504 }));
	render(Dashboard);
	await serverShows(lamp('Desk', false, 'Attic'));
	await fireEvent.click(turnOn('Attic'));
	await vi.waitFor(() => expect(screen.getByRole('alert').textContent).toBe('Desk did not respond'));
	expect(turnOn('Attic').disabled).toBe(false);

	fetchMock.mockImplementationOnce(async () => new Response('', { status: 500 }));
	await fireEvent.click(turnOn('Attic'));
	await vi.waitFor(() => expect(screen.getByRole('alert').textContent).toBe('The command failed'));

	fetchMock.mockImplementationOnce(async () => new Response(null, { status: 204 }));
	await fireEvent.click(turnOn('Attic'));
	expect(screen.queryByRole('alert')).toBeNull();
});

test('the lights of a room wait for the connection', async () => {
	render(Dashboard);
	await serverShows(lamp('Desk', false, 'Attic'));
	expect([turnOn('Attic').disabled, turnOff('Attic').disabled]).toEqual([false, false]);
	FakeSocket.latest.onclose!({ reason: '' });
	await tick();
	expect([turnOn('Attic').disabled, turnOff('Attic').disabled]).toEqual([true, true]);
});
