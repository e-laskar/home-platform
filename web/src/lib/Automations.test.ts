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

const light = (id: string, name: string, brightness: number | null) => ({
	id,
	name,
	kind: 'light',
	on: false,
	brightness,
	reportedAt: 0
});

const devices = [
	{ id: 'hall-button', name: 'Hall button', kind: 'button', lastPress: null },
	light('kitchen', 'Kitchen', null),
	light('living-room', 'Living room', 100),
	{ id: 'porch-button', name: 'Porch button', kind: 'button', lastPress: null }
];

const turnOnKitchen = {
	id: 1,
	name: 'Night light',
	trigger: { type: 'press', device: 'hall-button', press: 'double' },
	action: { device: 'kitchen', command: { type: 'turn_on' } }
};

async function serverShows(automations: object[]) {
	FakeSocket.latest.onmessage!({ data: JSON.stringify({ devices, automations }) });
	await tick();
}

const section = () => within(screen.getByRole('region', { name: 'Automations' }));
const nameField = () => section().getByRole<HTMLInputElement>('textbox', { name: 'Name' });
const choose = (label: string) => section().getByRole<HTMLSelectElement>('combobox', { name: label });
const timeField = () => section().getByLabelText<HTMLInputElement>('Time');
const offset = () => section().getByRole<HTMLInputElement>('spinbutton', { name: 'Minutes after (negative: before)' });
const brightness = () => section().queryByRole<HTMLInputElement>('spinbutton', { name: 'Brightness' });
const button = (name: string) => section().getByRole<HTMLButtonElement>('button', { name });
const sentAutomation = () => JSON.parse(String(fetchMock.mock.lastCall![1]!.body));

test('automations are listed as sentences', async () => {
	render(Dashboard);
	await serverShows([]);
	expect(section().getByText('No automations yet.')).toBeTruthy();

	await serverShows([
		turnOnKitchen,
		{
			id: 2,
			name: 'Leaving',
			trigger: { type: 'press', device: 'porch-button', press: 'short' },
			action: { device: 'kitchen', command: { type: 'turn_off' } }
		},
		{
			id: 3,
			name: 'Reading',
			trigger: { type: 'press', device: 'hall-button', press: 'long' },
			action: { device: 'living-room', command: { type: 'set_brightness', percent: 40 } }
		},
		{
			id: 4,
			name: 'Attic',
			trigger: { type: 'press', device: 'cellar-button', press: 'short' },
			action: { device: 'attic', command: { type: 'turn_on' } }
		},
		{
			id: 5,
			name: 'Wake up',
			trigger: { type: 'time', at: '07:30' },
			action: { device: 'kitchen', command: { type: 'turn_on' } }
		},
		{
			id: 6,
			name: 'Dusk',
			trigger: { type: 'sun', event: 'sunset', offsetMinutes: 15 },
			action: { device: 'kitchen', command: { type: 'turn_on' } }
		},
		{
			id: 7,
			name: 'Dawn',
			trigger: { type: 'sun', event: 'sunrise', offsetMinutes: -30 },
			action: { device: 'living-room', command: { type: 'set_brightness', percent: 40 } }
		},
		{
			id: 8,
			name: 'Night',
			trigger: { type: 'sun', event: 'sunset', offsetMinutes: 0 },
			action: { device: 'kitchen', command: { type: 'turn_off' } }
		}
	]);

	const listed = section()
		.getAllByRole('listitem')
		.map((item) => [item.querySelector('strong')!.textContent, item.querySelector('span')!.textContent]);
	expect(listed).toEqual([
		['Night light', 'When Hall button gets a double press, turn on Kitchen'],
		['Leaving', 'When Porch button gets a short press, turn off Kitchen'],
		['Reading', 'When Hall button gets a long press, set Living room to 40%'],
		['Attic', 'When cellar-button gets a short press, turn on attic'],
		['Wake up', 'At 07:30, turn on Kitchen'],
		['Dusk', '15 minutes after sunset, turn on Kitchen'],
		['Dawn', '30 minutes before sunrise, set Living room to 40%'],
		['Night', 'At sunset, turn off Kitchen']
	]);
	expect(section().queryByText('No automations yet.')).toBeNull();
});

test('a new automation is sent, and listed only once the server says so', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(turnOnKitchen), { status: 201 }));
	render(Dashboard);
	await serverShows([]);

	await fireEvent.click(button('Add an automation'));
	expect(nameField().value).toBe('');
	expect(choose('Trigger').value).toBe('press');
	expect(choose('Button').value).toBe('hall-button');
	expect(choose('Press').value).toBe('short');
	expect(choose('Light').value).toBe('kitchen');
	expect(choose('Command').value).toBe('turn_on');
	const buttons = [...choose('Button').options].map((option) => option.textContent);
	expect(buttons).toEqual(['Hall button', 'Porch button']);
	const lights = [...choose('Light').options].map((option) => option.textContent);
	expect(lights).toEqual(['Kitchen', 'Living room']);
	expect(brightness()).toBeNull();

	await fireEvent.input(nameField(), { target: { value: 'Night light' } });
	await fireEvent.change(choose('Press'), { target: { value: 'double' } });
	await fireEvent.click(button('Save automation'));

	expect(fetchMock.mock.lastCall![0]).toBe('/api/automations');
	expect(fetchMock.mock.lastCall![1]!.method).toBe('POST');
	expect(sentAutomation()).toEqual({
		name: 'Night light',
		trigger: { type: 'press', device: 'hall-button', press: 'double' },
		action: { device: 'kitchen', command: { type: 'turn_on' } }
	});
	await vi.waitFor(() => expect(section().queryByRole('combobox')).toBeNull());
	expect(section().getByText('No automations yet.')).toBeTruthy();
	await serverShows([turnOnKitchen]);
	expect(section().getByText('Night light')).toBeTruthy();
	expect(section().getByText('When Hall button gets a double press, turn on Kitchen')).toBeTruthy();
});

test('an automation can dim a light to the brightness chosen', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(turnOnKitchen), { status: 201 }));
	render(Dashboard);
	await serverShows([]);
	await fireEvent.click(button('Add an automation'));

	await fireEvent.change(choose('Light'), { target: { value: 'living-room' } });
	await fireEvent.change(choose('Command'), { target: { value: 'set_brightness' } });
	expect(brightness()!.value).toBe('100');
	await fireEvent.input(brightness()!, { target: { value: '40' } });
	await fireEvent.click(button('Save automation'));

	expect(sentAutomation().action).toEqual({
		device: 'living-room',
		command: { type: 'set_brightness', percent: 40 }
	});
});

test('an automation can start at a time of day', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(turnOnKitchen), { status: 201 }));
	render(Dashboard);
	await serverShows([]);
	await fireEvent.click(button('Add an automation'));

	await fireEvent.change(choose('Trigger'), { target: { value: 'time' } });
	expect(section().queryByRole('combobox', { name: 'Button' })).toBeNull();
	expect(section().queryByRole('combobox', { name: 'Sun' })).toBeNull();
	expect(timeField().value).toBe('');
	await fireEvent.input(timeField(), { target: { value: '07:30' } });
	await fireEvent.click(button('Save automation'));

	expect(sentAutomation().trigger).toEqual({ type: 'time', at: '07:30' });
});

test('an automation can start before or after sunrise or sunset', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(turnOnKitchen), { status: 201 }));
	render(Dashboard);
	await serverShows([]);
	await fireEvent.click(button('Add an automation'));

	await fireEvent.change(choose('Trigger'), { target: { value: 'sun' } });
	expect(section().queryByRole('combobox', { name: 'Press' })).toBeNull();
	expect(section().queryByLabelText('Time')).toBeNull();
	expect(choose('Sun').value).toBe('sunrise');
	expect(offset().value).toBe('0');
	await fireEvent.change(choose('Sun'), { target: { value: 'sunset' } });
	await fireEvent.input(offset(), { target: { value: '-30' } });
	await fireEvent.click(button('Save automation'));

	expect(sentAutomation().trigger).toEqual({ type: 'sun', event: 'sunset', offsetMinutes: -30 });
});

test('changing a timed automation starts from its time or sun', async () => {
	render(Dashboard);
	await serverShows([
		{ ...turnOnKitchen, id: 5, name: 'Wake up', trigger: { type: 'time', at: '07:30' } },
		{ ...turnOnKitchen, id: 6, name: 'Dusk', trigger: { type: 'sun', event: 'sunset', offsetMinutes: 15 } }
	]);

	await fireEvent.click(button('Edit Wake up'));
	expect(choose('Trigger').value).toBe('time');
	expect(timeField().value).toBe('07:30');
	await fireEvent.click(button('Cancel'));

	await fireEvent.click(button('Edit Dusk'));
	expect(choose('Trigger').value).toBe('sun');
	expect(choose('Sun').value).toBe('sunset');
	expect(offset().value).toBe('15');
});

test('changing an automation starts from it and puts it at its id', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(turnOnKitchen)));
	render(Dashboard);
	await serverShows([
		{
			...turnOnKitchen,
			id: 7,
			action: { device: 'living-room', command: { type: 'set_brightness', percent: 40 } }
		}
	]);

	await fireEvent.click(button('Edit Night light'));
	expect(nameField().value).toBe('Night light');
	expect(choose('Button').value).toBe('hall-button');
	expect(choose('Press').value).toBe('double');
	expect(choose('Light').value).toBe('living-room');
	expect(choose('Command').value).toBe('set_brightness');
	expect(brightness()!.value).toBe('40');
	expect(button('Add an automation').disabled).toBe(true);

	await fireEvent.input(nameField(), { target: { value: 'Dark night' } });
	await fireEvent.change(choose('Command'), { target: { value: 'turn_off' } });
	await fireEvent.click(button('Save automation'));

	expect(fetchMock.mock.lastCall![0]).toBe('/api/automations/7');
	expect(sentAutomation().name).toBe('Dark night');
	expect(fetchMock.mock.lastCall![1]!.method).toBe('PUT');
	expect(sentAutomation().action).toEqual({ device: 'living-room', command: { type: 'turn_off' } });
	await vi.waitFor(() => expect(section().queryByRole('combobox')).toBeNull());
});

test('a refused automation is reported and the form stays open', async () => {
	const body = '{"message":"Kitchen does not support this command"}';
	fetchMock.mockResolvedValueOnce(new Response(body, { status: 422 }));
	render(Dashboard);
	await serverShows([]);
	await fireEvent.click(button('Add an automation'));

	await fireEvent.click(button('Save automation'));

	const alert = await vi.waitFor(() => screen.getByRole('alert'));
	expect(alert.textContent).toBe('Kitchen does not support this command');
	expect(choose('Button')).toBeTruthy();

	fetchMock.mockResolvedValueOnce(new Response(JSON.stringify(turnOnKitchen), { status: 201 }));
	const pageWouldReload = await fireEvent.submit(choose('Button').form!);
	expect(pageWouldReload).toBe(false);
	expect(screen.queryByRole('alert')).toBeNull();
});

test('cancelling sends nothing', async () => {
	render(Dashboard);
	await serverShows([turnOnKitchen]);

	await fireEvent.click(button('Edit Night light'));
	await fireEvent.click(button('Cancel'));

	expect(section().queryByRole('combobox')).toBeNull();
	expect(fetchMock).not.toHaveBeenCalled();
	expect(button('Add an automation').disabled).toBe(false);
});

test('deleting an automation asks the server, which then stops listing it', async () => {
	fetchMock.mockResolvedValue(new Response(null, { status: 204 }));
	render(Dashboard);
	await serverShows([turnOnKitchen]);

	await fireEvent.click(button('Delete Night light'));

	expect(fetchMock.mock.lastCall![0]).toBe('/api/automations/1');
	expect(fetchMock.mock.lastCall![1]!.method).toBe('DELETE');
	await serverShows([]);
	expect(section().getByText('No automations yet.')).toBeTruthy();
});

test('a failed deletion is reported', async () => {
	fetchMock.mockResolvedValueOnce(new Response(null, { status: 500 }));
	render(Dashboard);
	await serverShows([turnOnKitchen]);

	await fireEvent.click(button('Delete Night light'));

	const alert = await vi.waitFor(() => screen.getByRole('alert'));
	expect(alert.textContent).toBe('Deleting the automation failed');
	fetchMock.mockResolvedValueOnce(new Response(null, { status: 204 }));
	await fireEvent.click(button('Delete Night light'));
	expect(screen.queryByRole('alert')).toBeNull();
});

test('automations cannot be changed while disconnected', async () => {
	render(Dashboard);
	await serverShows([turnOnKitchen]);
	await fireEvent.click(button('Add an automation'));
	expect(button('Save automation').disabled).toBe(false);

	FakeSocket.latest.onclose!({ reason: '' });
	await tick();

	expect(button('Add an automation').disabled).toBe(true);
	expect(button('Save automation').disabled).toBe(true);
	expect(button('Edit Night light').disabled).toBe(true);
	expect(button('Delete Night light').disabled).toBe(true);
});
