import { cleanup, fireEvent, render, screen, within } from '@testing-library/svelte';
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

const white = (kelvin: number) => ({ kelvin, warmest: 2200, coolest: 6500 });

const livingRoom = (on: boolean, brightness: number | null, kelvin: number) => ({
	id: 'living-room',
	name: 'Living room',
	kind: 'light',
	on,
	brightness,
	white: white(kelvin),
	reportedAt: 0
});

const kitchen = {
	id: 'kitchen',
	name: 'Kitchen',
	kind: 'light',
	on: false,
	brightness: null,
	white: null,
	reportedAt: 0
};

async function serverShows(devices: object[], more: object = {}) {
	const data = JSON.stringify({
		devices,
		automations: [],
		scenes: [],
		place: null,
		alerts: false,
		...more
	});
	FakeSocket.latest.onmessage!({ data });
	await tick();
}

const warmth = () =>
	screen.getByRole<HTMLInputElement>('slider', {
		name: 'Living room color temperature'
	});
const sent = () => JSON.parse(String(fetchMock.mock.lastCall![1]!.body));

test('a light with white tones shows its color temperature and takes one from its range', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(livingRoom(true, 40, 2700))));
	render(Dashboard);
	await serverShows([livingRoom(true, 40, 4000), kitchen]);
	expect(screen.getByText('On at 40% · 4000 K')).toBeTruthy();
	expect([warmth().min, warmth().max, warmth().step, warmth().value]).toEqual(['2200', '6500', '100', '4000']);
	expect(warmth().classList.contains('warmth')).toBe(true);
	const brightness = screen.getByRole<HTMLInputElement>('slider', { name: 'Living room brightness' });
	expect(brightness.classList.contains('warmth')).toBe(false);
	expect(screen.queryByRole('slider', { name: 'Kitchen color temperature' })).toBeNull();

	await fireEvent.change(warmth(), { target: { value: '2700' } });
	await vi.advanceTimersByTimeAsync(SETTLE_MS);

	expect(fetchMock.mock.lastCall![0]).toBe('/api/devices/living-room/commands');
	expect(sent()).toEqual({ type: 'set_color_temperature', kelvin: 2700 });
	expect(screen.getByText('On at 40% · 4000 K')).toBeTruthy();
	await serverShows([livingRoom(true, 40, 2700), kitchen]);
	expect(screen.getByText('On at 40% · 2700 K')).toBeTruthy();
	expect(warmth().value).toBe('2700');
});

test('the color temperature slider follows the light, goes back if it does not respond, and works while off', async () => {
	fetchMock.mockResolvedValueOnce(new Response(JSON.stringify(livingRoom(true, null, 3000))));
	render(Dashboard);
	await serverShows([livingRoom(false, null, 4000)]);
	expect(screen.getByText('Off')).toBeTruthy();
	expect(warmth().disabled).toBe(false);

	await fireEvent.change(warmth(), { target: { value: '2900' } });
	await vi.waitFor(() => expect(warmth().value).toBe('3000'));

	await serverShows([livingRoom(true, null, 3000)]);
	expect(screen.getByText('On · 3000 K')).toBeTruthy();
	const body = '{"message":"Living room did not respond"}';
	fetchMock.mockResolvedValueOnce(new Response(body, { status: 504 }));
	await fireEvent.change(warmth(), { target: { value: '5000' } });
	await vi.waitFor(() => expect(warmth().value).toBe('3000'));
	expect(screen.getByRole('alert').textContent).toBe('Living room did not respond');
});

test('the color temperature waits for the connection', async () => {
	render(Dashboard);
	await serverShows([livingRoom(true, 100, 4000)]);
	FakeSocket.latest.onclose!(new CloseEvent('close'));
	await tick();
	expect(warmth().disabled).toBe(true);
});

const scenes = () => within(screen.getByRole('region', { name: 'Scenes' }));

test('a scene sets the color temperature of a light within its range', async () => {
	fetchMock.mockImplementation(async () => new Response(JSON.stringify({ id: 1, name: 'Evening', steps: [] })));
	render(Dashboard);
	await serverShows([livingRoom(true, 100, 4000), kitchen], {
		scenes: [
			{
				id: 2,
				name: 'Cosy',
				steps: [
					{
						device: 'living-room',
						command: {
							type: 'set_color_temperature',
							kelvin: 2200,
							percent: 30
						}
					},
					{
						device: 'kitchen',
						command: { type: 'set_color_temperature', kelvin: 2700 }
					}
				]
			}
		]
	});
	expect(scenes().getByText('Set Living room to 30% at 2200 K, set Kitchen to 2700 K')).toBeTruthy();
	await fireEvent.click(scenes().getByRole('button', { name: 'Add a scene' }));
	const choice = (name: string) => scenes().getByRole<HTMLSelectElement>('combobox', { name });
	expect([...choice('Kitchen').options].map((option) => option.value)).toEqual(['', 'turn_on', 'turn_off']);
	expect([...choice('Living room').options].map((option) => option.value)).toEqual([
		'',
		'turn_on',
		'turn_off',
		'set_brightness',
		'set_color_temperature'
	]);
	expect(choice('Living room').options[4].textContent).toBe('Set the color temperature');

	await fireEvent.input(scenes().getByRole('textbox', { name: 'Scene name' }), {
		target: { value: 'Evening' }
	});
	await fireEvent.change(choice('Living room'), { target: { value: 'turn_on' } });
	expect(scenes().queryByRole('spinbutton', { name: 'Living room color temperature' })).toBeNull();
	await fireEvent.change(choice('Living room'), { target: { value: 'set_color_temperature' } });
	const kelvin = scenes().getByRole<HTMLInputElement>('spinbutton', {
		name: 'Living room color temperature'
	});
	expect([kelvin.value, kelvin.min, kelvin.max, kelvin.step]).toEqual(['2700', '2200', '6500', '100']);
	await fireEvent.input(kelvin, { target: { value: '3000' } });
	await fireEvent.click(scenes().getByRole('button', { name: 'Save scene' }));

	const steps = [
		{
			device: 'living-room',
			command: { type: 'set_color_temperature', kelvin: 3000 }
		}
	];
	expect(sent()).toEqual({ name: 'Evening', steps });
});

test('a scene being changed shows the color temperature it sets', async () => {
	render(Dashboard);
	const step = {
		device: 'living-room',
		command: { type: 'set_color_temperature', kelvin: 2400 }
	};
	await serverShows([livingRoom(true, 100, 4000)], {
		scenes: [{ id: 2, name: 'Cosy', steps: [step] }]
	});
	await fireEvent.click(scenes().getByRole('button', { name: 'Edit scene Cosy' }));
	const kelvin = scenes().getByRole<HTMLInputElement>('spinbutton', {
		name: 'Living room color temperature'
	});
	expect(kelvin.value).toBe('2400');
});

const automations = () => within(screen.getByRole('region', { name: 'Automations' }));

test('an automation sets the color temperature of the lights with white tones', async () => {
	fetchMock.mockImplementation(async () => new Response('{}'));
	const warm = {
		id: 1,
		name: 'Evening',
		triggers: [{ type: 'time', at: '21:00' }],
		action: {
			devices: ['living-room'],
			command: { type: 'set_color_temperature', kelvin: 2200 }
		},
		conditions: []
	};
	render(Dashboard);
	await serverShows([livingRoom(true, 100, 4000), kitchen], {
		automations: [warm]
	});
	expect(automations().getByText('At 21:00, set Living room to 2200 K')).toBeTruthy();
	await fireEvent.click(automations().getByRole('button', { name: 'Add an automation' }));
	const command = automations().getByRole<HTMLSelectElement>('combobox', {
		name: 'Command'
	});
	expect([...command.options].map((option) => option.value)).toContain('set_color_temperature');

	await fireEvent.change(command, {
		target: { value: 'set_color_temperature' }
	});
	const devices = within(automations().getByRole('group', { name: 'Devices' }));
	expect(devices.getAllByRole('checkbox').map((box) => box.parentElement!.textContent!.trim())).toEqual([
		'Living room'
	]);
	const kelvin = automations().getByRole<HTMLInputElement>('spinbutton', {
		name: 'Color temperature'
	});
	expect([kelvin.value, kelvin.min, kelvin.max, kelvin.step]).toEqual(['2700', '1000', '10000', '100']);
	await fireEvent.input(automations().getByRole('textbox', { name: 'Name' }), {
		target: { value: 'Night' }
	});
	await fireEvent.input(kelvin, { target: { value: '2200' } });
	await fireEvent.click(devices.getByRole('checkbox', { name: 'Living room' }));
	await fireEvent.click(automations().getByRole('button', { name: 'Save automation' }));

	expect(sent().action).toEqual({
		devices: ['living-room'],
		command: { type: 'set_color_temperature', kelvin: 2200 }
	});
});

test('an automation being changed shows the color temperature it sets', async () => {
	const warm = {
		id: 1,
		name: 'Evening',
		triggers: [{ type: 'time', at: '21:00' }],
		action: {
			devices: ['living-room'],
			command: { type: 'set_color_temperature', kelvin: 2400, percent: 30 }
		},
		conditions: []
	};
	render(Dashboard);
	await serverShows([livingRoom(true, 100, 4000)], { automations: [warm] });
	expect(automations().getByText('At 21:00, set Living room to 30% at 2400 K')).toBeTruthy();
	await fireEvent.click(automations().getByRole('button', { name: 'Edit Evening' }));
	expect(
		automations().getByRole<HTMLInputElement>('spinbutton', {
			name: 'Color temperature'
		}).value
	).toBe('2400');
});

test('a scene that sets a light without white tones to a color temperature shows no field for it', async () => {
	render(Dashboard);
	const step = { device: 'kitchen', command: { type: 'set_color_temperature', kelvin: 2700 } };
	await serverShows([livingRoom(true, 100, 4000), kitchen], { scenes: [{ id: 2, name: 'Old', steps: [step] }] });
	await fireEvent.click(scenes().getByRole('button', { name: 'Edit scene Old' }));
	expect(scenes().queryByRole('spinbutton', { name: 'Kitchen color temperature' })).toBeNull();
});

test('the history tells the color temperature a light was set to', async () => {
	const entries = [
		{
			id: 2,
			device: 'living-room',
			at: Date.UTC(2026, 11, 23, 20, 0),
			change: { type: 'light', on: true, brightness: null, kelvin: 2700 },
			cause: { type: 'dashboard' }
		},
		{
			id: 1,
			device: 'living-room',
			at: Date.UTC(2026, 11, 23, 19, 0),
			change: { type: 'light', on: true, brightness: 40, kelvin: 4000 },
			cause: { type: 'dashboard' }
		}
	];
	fetchMock.mockResolvedValueOnce(new Response(JSON.stringify({ entries })));
	render(Dashboard);
	await serverShows([livingRoom(true, 40, 4000)]);
	await fireEvent.click(screen.getByRole('link', { name: 'History' }));
	const history = () => within(screen.getByRole('region', { name: 'History' }));
	await vi.waitFor(() => expect(history().queryAllByRole('listitem')).toHaveLength(2));
	const lines = history()
		.getAllByRole('listitem')
		.map((item) => item.textContent!.replace(/\s+/g, ' ').trim());
	expect(lines[0]).toContain('Living room turned on at 2700 K from the dashboard');
	expect(lines[1]).toContain('Living room turned on at 40% and 4000 K from the dashboard');
});
