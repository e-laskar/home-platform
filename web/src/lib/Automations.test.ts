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
	action: { device: 'kitchen', command: { type: 'turn_on' } },
	conditions: []
};

async function serverShows(automations: object[]) {
	const sent = automations.map((automation) => ({ conditions: [], ...automation }));
	FakeSocket.latest.onmessage!({ data: JSON.stringify({ devices, automations: sent }) });
	await tick();
}

const section = () => within(screen.getByRole('region', { name: 'Automations' }));
const nameField = () => section().getByRole<HTMLInputElement>('textbox', { name: 'Name' });
const choose = (label: string) => section().getByRole<HTMLSelectElement>('combobox', { name: label });
const timeField = () => section().getByLabelText<HTMLInputElement>('Time');
const offset = () => section().getByRole<HTMLInputElement>('spinbutton', { name: 'Minutes after (negative: before)' });
const check = (name: string) => section().getByRole<HTMLInputElement>('checkbox', { name });
const field = (label: string) => section().getByLabelText<HTMLInputElement>(label);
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
		},
		{
			id: 9,
			name: 'Late',
			trigger: { type: 'time', at: '23:30' },
			action: { device: 'kitchen', command: { type: 'turn_on' } },
			conditions: [
				{ type: 'between', from: '22:00', to: '06:00' },
				{ type: 'light', device: 'living-room', on: false },
				{ type: 'light', device: 'kitchen', on: true },
				{ type: 'days', days: ['monday', 'friday'] },
				{ type: 'days', days: ['sunday'] }
			]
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
		['Night', 'At sunset, turn off Kitchen'],
		[
			'Late',
			'At 23:30, turn on Kitchen, only between 22:00 and 06:00, only if Living room is off, ' +
				'only if Kitchen is on, only on Monday and Friday, only on Sunday'
		]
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
		action: { device: 'kitchen', command: { type: 'turn_on' } },
		conditions: []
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

test('an automation can act only in a time window, when a light is on or off, and on some days', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(turnOnKitchen), { status: 201 }));
	render(Dashboard);
	await serverShows([]);
	await fireEvent.click(button('Add an automation'));
	expect(check('Only between').checked).toBe(false);
	expect(section().queryByLabelText('From')).toBeNull();
	expect(section().queryByRole('combobox', { name: 'Checked light' })).toBeNull();
	expect(section().queryByRole('checkbox', { name: 'Monday' })).toBeNull();

	await fireEvent.click(check('Only between'));
	await fireEvent.input(field('From'), { target: { value: '22:00' } });
	await fireEvent.input(field('To'), { target: { value: '06:00' } });
	await fireEvent.click(check('Only if a light is'));
	expect(choose('Checked light').value).toBe('kitchen');
	expect(choose('State').value).toBe('on');
	await fireEvent.change(choose('Checked light'), { target: { value: 'living-room' } });
	await fireEvent.change(choose('State'), { target: { value: 'off' } });
	await fireEvent.click(check('Only on'));
	expect(check('Monday').checked).toBe(false);
	await fireEvent.click(check('Saturday'));
	await fireEvent.click(check('Sunday'));
	await fireEvent.click(button('Save automation'));

	expect(sentAutomation().conditions).toEqual([
		{ type: 'between', from: '22:00', to: '06:00' },
		{ type: 'light', device: 'living-room', on: false },
		{ type: 'days', days: ['saturday', 'sunday'] }
	]);
});

test('changing an automation starts from its conditions, which can be dropped', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(turnOnKitchen)));
	render(Dashboard);
	await serverShows([
		{
			...turnOnKitchen,
			conditions: [
				{ type: 'between', from: '21:15', to: '23:45' },
				{ type: 'light', device: 'living-room', on: true },
				{ type: 'days', days: ['tuesday', 'thursday'] }
			]
		}
	]);

	await fireEvent.click(button('Edit Night light'));
	expect(check('Only between').checked).toBe(true);
	expect(field('From').value).toBe('21:15');
	expect(field('To').value).toBe('23:45');
	expect(check('Only if a light is').checked).toBe(true);
	expect(choose('Checked light').value).toBe('living-room');
	expect(choose('State').value).toBe('on');
	expect(check('Only on').checked).toBe(true);
	const checkedDays = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'].filter(
		(day) => check(day).checked
	);
	expect(checkedDays).toEqual(['Tuesday', 'Thursday']);

	await fireEvent.click(check('Only between'));
	await fireEvent.click(check('Only on'));
	await fireEvent.click(button('Save automation'));

	expect(sentAutomation().conditions).toEqual([{ type: 'light', device: 'living-room', on: true }]);
});

test('a light condition can expect the light off', async () => {
	render(Dashboard);
	await serverShows([{ ...turnOnKitchen, conditions: [{ type: 'light', device: 'kitchen', on: false }] }]);

	await fireEvent.click(button('Edit Night light'));

	expect(choose('Checked light').value).toBe('kitchen');
	expect(choose('State').value).toBe('off');
	expect(check('Only between').checked).toBe(false);
	expect(check('Only on').checked).toBe(false);
});
