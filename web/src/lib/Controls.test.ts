import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import Dashboard from './Dashboard.svelte';
import { SETTLE_MS } from './Slider.svelte';
import { FakeSocket, fetchMock, installFakes, removeFakes } from './testing';

beforeEach(installFakes);
afterEach(() => {
	cleanup();
	removeFakes();
});

const plug = (on: boolean) => ({ id: 'kettle', name: 'Kettle', kind: 'plug', on, reportedAt: 0 });
const cover = (open: boolean, position: number | null) => ({
	id: 'shutters',
	name: 'Shutters',
	kind: 'cover',
	open,
	position,
	reportedAt: 0
});
const thermostat = (target: number) => ({
	id: 'heating',
	name: 'Heating',
	kind: 'thermostat',
	target,
	reportedAt: 0,
	levels: { temperature: 18.2 }
});

async function serverShows(...devices: object[]) {
	FakeSocket.latest.onmessage!({ data: JSON.stringify({ devices, automations: [], scenes: [], place: null, alerts: false }) });
	await tick();
}

async function disconnect() {
	FakeSocket.latest.onclose!({ reason: '' });
	await tick();
}

const button = (name: string) => screen.getByRole<HTMLButtonElement>('button', { name });
const answers = (device: object) => fetchMock.mockImplementation(async () => new Response(JSON.stringify(device)));
const fails = (message: string) =>
	fetchMock.mockImplementationOnce(async () => new Response(JSON.stringify({ message }), { status: 504 }));
const sent = () => [fetchMock.mock.lastCall![0], JSON.parse(String(fetchMock.mock.lastCall![1]!.body))];
const alert = () => screen.queryByRole('alert')?.textContent;

test('a plug is switched like a light, without a brightness', async () => {
	answers(plug(true));
	render(Dashboard);
	await serverShows(plug(false));
	expect(screen.queryByRole('slider')).toBeNull();
	expect(screen.getByText('Off')).toBeTruthy();

	await fireEvent.click(screen.getByRole('switch', { name: 'Kettle' }));
	expect(sent()).toEqual(['/api/devices/kettle/commands', { type: 'turn_on' }]);
	await serverShows(plug(true));
	expect(screen.getByText('On')).toBeTruthy();
});

test('a cover shows how far it is open', async () => {
	render(Dashboard);
	await serverShows(cover(false, 0));
	expect(screen.getByText('Closed')).toBeTruthy();
	await serverShows(cover(true, 40));
	expect(screen.getByText('Open at 40%')).toBeTruthy();
	expect(screen.getByRole<HTMLInputElement>('slider', { name: 'Shutters position' }).value).toBe('40');
	await serverShows(cover(true, null));
	expect(screen.getAllByText('Open')).toHaveLength(2);
	expect(screen.queryByRole('slider')).toBeNull();
});

test('a cover opens, stops and closes from its buttons', async () => {
	answers(cover(true, 100));
	render(Dashboard);
	await serverShows(cover(true, 40));

	for (const [name, type] of [
		['Open Shutters', 'open'],
		['Stop Shutters', 'stop'],
		['Close Shutters', 'close']
	]) {
		await fireEvent.click(button(name));
		expect(sent()).toEqual(['/api/devices/shutters/commands', { type }]);
	}
});

test('a cover moves to where its slider settles, and the slider goes back if it does not', async () => {
	render(Dashboard);
	await serverShows(cover(true, 40));
	const slider = screen.getByRole<HTMLInputElement>('slider', { name: 'Shutters position' });
	expect(slider.min).toBe('0');

	fails('Shutters did not respond');
	await fireEvent.change(slider, { target: { value: '70' } });
	await vi.advanceTimersByTimeAsync(SETTLE_MS);
	expect(sent()).toEqual(['/api/devices/shutters/commands', { type: 'set_position', percent: 70 }]);
	await vi.waitFor(() => expect(slider.value).toBe('40'));
	expect(alert()).toBe('Shutters did not respond');

	answers(cover(true, 65));
	await fireEvent.change(slider, { target: { value: '70' } });
	await vi.advanceTimersByTimeAsync(SETTLE_MS);
	await vi.waitFor(() => expect(slider.value).toBe('65'));
	expect(alert()).toBeUndefined();
});

test('a cover and a thermostat wait for the connection', async () => {
	render(Dashboard);
	await serverShows(cover(true, 40), thermostat(19));
	const names = ['Open Shutters', 'Stop Shutters', 'Close Shutters', 'Lower Heating', 'Raise Heating'];
	const slider = () => screen.getByRole<HTMLInputElement>('slider');
	expect(names.map((name) => button(name).disabled)).toEqual(names.map(() => false));
	expect(slider().disabled).toBe(false);

	await disconnect();
	expect(names.map((name) => button(name).disabled)).toEqual(names.map(() => true));
	expect(slider().disabled).toBe(true);
});

test('a thermostat is set half a degree at a time, once the last change is answered', async () => {
	let answer: (response: Response) => void = () => {};
	fetchMock.mockImplementation(() => new Promise((resolve) => (answer = resolve)));
	render(Dashboard);
	await serverShows(thermostat(19));
	expect(screen.getByText('Set to 19 °C')).toBeTruthy();
	expect(screen.getByText('Temperature: 18.2 °C')).toBeTruthy();

	for (const [name, target] of [
		['Raise Heating', 19.5],
		['Lower Heating', 18.5]
	] as const) {
		await fireEvent.click(button(name));
		expect(sent()).toEqual(['/api/devices/heating/commands', { type: 'set_target', target }]);
		expect(button('Raise Heating').disabled).toBe(true);
		expect(button('Lower Heating').disabled).toBe(true);
		answer(new Response(JSON.stringify(thermostat(target))));
		await vi.waitFor(() => expect(button(name).disabled).toBe(false));
	}
	expect(screen.getByText('Set to 19 °C')).toBeTruthy();
});

test('a thermostat that does not respond is reported until the next change', async () => {
	render(Dashboard);
	await serverShows(thermostat(19));
	fails('Heating did not respond');
	await fireEvent.click(button('Raise Heating'));
	await vi.waitFor(() => expect(alert()).toBe('Heating did not respond'));
	expect(button('Raise Heating').disabled).toBe(false);

	answers(thermostat(19.5));
	await fireEvent.click(button('Raise Heating'));
	expect(alert()).toBeUndefined();
});

test('a thermostat stays between 5 °C and 35 °C', async () => {
	answers(thermostat(35));
	render(Dashboard);
	for (const [now, name, target, other] of [
		[34.8, 'Raise Heating', 35, 'Lower Heating'],
		[5.2, 'Lower Heating', 5, 'Raise Heating']
	] as const) {
		await serverShows(thermostat(now));
		await fireEvent.click(button(name));
		expect(sent()[1]).toEqual({ type: 'set_target', target });
		await vi.waitFor(() => expect(button(name).disabled).toBe(false));
		await serverShows(thermostat(target));
		expect(button(name).disabled).toBe(true);
		expect(button(other).disabled).toBe(false);
	}
});

test('a refused name for a cover or a thermostat is reported', async () => {
	render(Dashboard);
	await serverShows(cover(true, 40), thermostat(19));
	for (const name of ['Shutters', 'Heating']) {
		await fireEvent.click(button(`Rename ${name}`));
		fails(`${name} is taken`);
		await fireEvent.click(button('Save'));
		await vi.waitFor(() => expect(alert()).toBe(`${name} is taken`));
		await fireEvent.click(button('Cancel'));
	}
});
