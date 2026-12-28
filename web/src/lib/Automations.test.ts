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
	triggers: [{ type: 'press', device: 'hall-button', press: 'double' }],
	action: { devices: ['kitchen'], command: { type: 'turn_on' } },
	conditions: []
};

async function serverShows(automations: object[]) {
	const sent = automations.map((automation) => ({ conditions: [], ...automation }));
	FakeSocket.latest.onmessage!({ data: JSON.stringify({ devices, automations: sent, scenes: [] }) });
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
const lights = () => within(section().getByRole('group', { name: 'Devices' }));
const checkedLights = () =>
	lights()
		.getAllByRole<HTMLInputElement>('checkbox')
		.filter((box) => box.checked)
		.map((box) => box.parentElement!.textContent!.trim());
const triggerGroups = () => section().getAllByRole('group', { name: /^Trigger/ });
const inTrigger = (position: number) => within(section().getByRole('group', { name: `Trigger ${position}` }));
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
			triggers: [{ type: 'press', device: 'porch-button', press: 'short' }],
			action: { devices: ['kitchen'], command: { type: 'turn_off' } }
		},
		{
			id: 3,
			name: 'Reading',
			triggers: [{ type: 'press', device: 'hall-button', press: 'long' }],
			action: { devices: ['living-room'], command: { type: 'set_brightness', percent: 40 } }
		},
		{
			id: 4,
			name: 'Attic',
			triggers: [{ type: 'press', device: 'cellar-button', press: 'short' }],
			action: { devices: ['attic'], command: { type: 'turn_on' } }
		},
		{
			id: 5,
			name: 'Wake up',
			triggers: [{ type: 'time', at: '07:30' }],
			action: { devices: ['kitchen'], command: { type: 'turn_on' } }
		},
		{
			id: 6,
			name: 'Dusk',
			triggers: [{ type: 'sun', event: 'sunset', offsetMinutes: 15 }],
			action: { devices: ['kitchen'], command: { type: 'turn_on' } }
		},
		{
			id: 7,
			name: 'Dawn',
			triggers: [{ type: 'sun', event: 'sunrise', offsetMinutes: -30 }],
			action: { devices: ['living-room'], command: { type: 'set_brightness', percent: 40 } }
		},
		{
			id: 8,
			name: 'Night',
			triggers: [{ type: 'sun', event: 'sunset', offsetMinutes: 0 }],
			action: { devices: ['kitchen'], command: { type: 'turn_off' } }
		},
		{
			id: 9,
			name: 'Late',
			triggers: [{ type: 'time', at: '23:30' }],
			action: { devices: ['kitchen'], command: { type: 'turn_on' } },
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
	expect(checkedLights()).toEqual([]);
	expect(choose('Command').value).toBe('turn_on');
	const buttons = [...choose('Button').options].map((option) => option.textContent);
	expect(buttons).toEqual(['Hall button', 'Porch button']);
	const offered = lights().getAllByRole('checkbox').map((box) => box.parentElement!.textContent!.trim());
	expect(offered).toEqual(['Kitchen', 'Living room']);
	expect(section().queryByRole('button', { name: 'Remove trigger 1' })).toBeNull();
	expect(brightness()).toBeNull();

	await fireEvent.input(nameField(), { target: { value: 'Night light' } });
	await fireEvent.change(choose('Press'), { target: { value: 'double' } });
	await fireEvent.click(check('Kitchen'));
	await fireEvent.click(button('Save automation'));

	expect(fetchMock.mock.lastCall![0]).toBe('/api/automations');
	expect(fetchMock.mock.lastCall![1]!.method).toBe('POST');
	expect(sentAutomation()).toEqual({
		name: 'Night light',
		triggers: [{ type: 'press', device: 'hall-button', press: 'double' }],
		action: { devices: ['kitchen'], command: { type: 'turn_on' } },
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

	await fireEvent.click(check('Living room'));
	await fireEvent.change(choose('Command'), { target: { value: 'set_brightness' } });
	expect(brightness()!.value).toBe('100');
	await fireEvent.input(brightness()!, { target: { value: '40' } });
	await fireEvent.click(button('Save automation'));

	expect(sentAutomation().action).toEqual({
		devices: ['living-room'],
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

	expect(sentAutomation().triggers).toEqual([{ type: 'time', at: '07:30' }]);
});

test('a time left empty is sent empty, for the server to refuse', async () => {
	fetchMock.mockResolvedValue(new Response(null, { status: 422 }));
	render(Dashboard);
	await serverShows([]);
	await fireEvent.click(button('Add an automation'));

	await fireEvent.change(choose('Trigger'), { target: { value: 'time' } });
	await fireEvent.click(button('Save automation'));

	expect(sentAutomation().triggers).toEqual([{ type: 'time', at: '' }]);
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

	expect(sentAutomation().triggers).toEqual([{ type: 'sun', event: 'sunset', offsetMinutes: -30 }]);
});

test('changing a timed automation starts from its time or sun', async () => {
	render(Dashboard);
	await serverShows([
		{ ...turnOnKitchen, id: 5, name: 'Wake up', triggers: [{ type: 'time', at: '07:30' }] },
		{ ...turnOnKitchen, id: 6, name: 'Dusk', triggers: [{ type: 'sun', event: 'sunset', offsetMinutes: 15 }] }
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
			action: { devices: ['living-room'], command: { type: 'set_brightness', percent: 40 } }
		}
	]);

	await fireEvent.click(button('Edit Night light'));
	expect(nameField().value).toBe('Night light');
	expect(choose('Button').value).toBe('hall-button');
	expect(choose('Press').value).toBe('double');
	expect(checkedLights()).toEqual(['Living room']);
	expect(choose('Command').value).toBe('set_brightness');
	expect(brightness()!.value).toBe('40');
	expect(button('Add an automation').disabled).toBe(true);

	await fireEvent.input(nameField(), { target: { value: 'Dark night' } });
	await fireEvent.change(choose('Command'), { target: { value: 'turn_off' } });
	await fireEvent.click(button('Save automation'));

	expect(fetchMock.mock.lastCall![0]).toBe('/api/automations/7');
	expect(sentAutomation().name).toBe('Dark night');
	expect(fetchMock.mock.lastCall![1]!.method).toBe('PUT');
	expect(sentAutomation().action).toEqual({ devices: ['living-room'], command: { type: 'turn_off' } });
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
	expect(section().queryByRole('combobox', { name: 'Checked light or plug' })).toBeNull();
	expect(section().queryByRole('checkbox', { name: 'Monday' })).toBeNull();

	await fireEvent.click(check('Only between'));
	await fireEvent.input(field('From'), { target: { value: '22:00' } });
	await fireEvent.input(field('To'), { target: { value: '06:00' } });
	await fireEvent.click(check('Only if a light or plug is'));
	expect(choose('Checked light or plug').value).toBe('kitchen');
	expect(choose('State').value).toBe('on');
	await fireEvent.change(choose('Checked light or plug'), { target: { value: 'living-room' } });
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
	expect(check('Only if a light or plug is').checked).toBe(true);
	expect(choose('Checked light or plug').value).toBe('living-room');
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

	expect(choose('Checked light or plug').value).toBe('kitchen');
	expect(choose('State').value).toBe('off');
	expect(check('Only between').checked).toBe(false);
	expect(check('Only on').checked).toBe(false);
});

const evening = {
	id: 3,
	name: 'Evening',
	triggers: [
		{ type: 'press', device: 'porch-button', press: 'long' },
		{ type: 'time', at: '19:00' },
		{ type: 'sun', event: 'sunset', offsetMinutes: -15 },
		{ type: 'press', device: 'hall-button', press: 'short' }
	],
	action: { devices: ['kitchen', 'living-room'], command: { type: 'turn_on' } },
	conditions: []
};

test('every trigger and every light of an automation is told', async () => {
	render(Dashboard);
	await serverShows([evening]);

	expect(
		section().getByText(
			'When Porch button gets a long press or at 19:00 or 15 minutes before sunset ' +
				'or when Hall button gets a short press, turn on Kitchen and Living room'
		)
	).toBeTruthy();
});

test('an automation can have several triggers and several lights', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(evening), { status: 201 }));
	render(Dashboard);
	await serverShows([]);
	await fireEvent.click(button('Add an automation'));

	await fireEvent.click(button('Add another trigger'));
	expect(triggerGroups()).toHaveLength(2);
	const second = inTrigger(2);
	await fireEvent.change(second.getByRole('combobox', { name: 'Trigger' }), { target: { value: 'time' } });
	await fireEvent.input(second.getByLabelText('Time'), { target: { value: '19:00' } });
	expect(inTrigger(1).getByRole<HTMLSelectElement>('combobox', { name: 'Trigger' }).value).toBe('press');
	await fireEvent.click(check('Kitchen'));
	await fireEvent.click(check('Living room'));
	await fireEvent.click(button('Save automation'));

	expect(sentAutomation().triggers).toEqual([
		{ type: 'press', device: 'hall-button', press: 'short' },
		{ type: 'time', at: '19:00' }
	]);
	expect(sentAutomation().action.devices).toEqual(['kitchen', 'living-room']);
});

test('changing an automation starts from all its triggers and lights, which can be removed', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(evening)));
	render(Dashboard);
	await serverShows([evening]);

	await fireEvent.click(button('Edit Evening'));
	expect(triggerGroups()).toHaveLength(4);
	expect(checkedLights()).toEqual(['Kitchen', 'Living room']);
	expect(inTrigger(1).getByRole<HTMLSelectElement>('combobox', { name: 'Button' }).value).toBe('porch-button');
	expect(inTrigger(2).getByLabelText<HTMLInputElement>('Time').value).toBe('19:00');
	expect(inTrigger(3).getByRole<HTMLSelectElement>('combobox', { name: 'Sun' }).value).toBe('sunset');
	expect(inTrigger(4).getByRole<HTMLSelectElement>('combobox', { name: 'Press' }).value).toBe('short');

	await fireEvent.click(button('Remove trigger 2'));
	await fireEvent.click(check('Kitchen'));
	await fireEvent.click(button('Save automation'));

	const [porch, , sunset, hall] = evening.triggers;
	expect(sentAutomation().triggers).toEqual([porch, sunset, hall]);
	expect(sentAutomation().action.devices).toEqual(['living-room']);
});

test('the last trigger cannot be removed', async () => {
	render(Dashboard);
	await serverShows([]);
	await fireEvent.click(button('Add an automation'));
	await fireEvent.click(button('Add another trigger'));

	await fireEvent.click(button('Remove trigger 1'));

	expect(triggerGroups()).toHaveLength(1);
	expect(section().queryByRole('button', { name: 'Remove trigger 1' })).toBeNull();
});

const sensors = [
	{ id: 'front-door', name: 'Front door', kind: 'contact', lastReading: null },
	{ id: 'hallway', name: 'Hallway', kind: 'motion', lastReading: null }
];

async function serverShowsSensors(automations: object[]) {
	const data = JSON.stringify({ devices: [...devices, ...sensors], automations, scenes: [] });
	FakeSocket.latest.onmessage!({ data });
	await tick();
}

const expecting = (device: string, reading: string) => ({ type: 'sensor', device, reading });

test('automations started by a sensor are told as sentences', async () => {
	render(Dashboard);
	const triggers = [
		expecting('front-door', 'open'),
		expecting('front-door', 'closed'),
		expecting('hallway', 'motion'),
		expecting('hallway', 'no_motion')
	];
	await serverShowsSensors([{ ...turnOnKitchen, triggers }]);

	expect(
		section().getByText(
			'When Front door opens or when Front door closes or when Hallway detects motion ' +
				'or when Hallway stops detecting motion, turn on Kitchen'
		)
	).toBeTruthy();
});

test('an automation can start from what a sensor reports', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(turnOnKitchen), { status: 201 }));
	render(Dashboard);
	await serverShowsSensors([]);
	await fireEvent.click(button('Add an automation'));

	await fireEvent.change(choose('Trigger'), { target: { value: 'sensor' } });
	expect(section().queryByRole('combobox', { name: 'Button' })).toBeNull();
	const offered = [...choose('Sensor').options].map((option) => option.text);
	expect(offered).toEqual([
		'Front door opens',
		'Front door closes',
		'Hallway detects motion',
		'Hallway stops detecting motion'
	]);
	await fireEvent.click(button('Save automation'));
	expect(sentAutomation().triggers).toEqual([expecting('front-door', 'open')]);
});

test('changing an automation starts from the sensor and reading it expects', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(turnOnKitchen)));
	render(Dashboard);
	await serverShowsSensors([{ ...turnOnKitchen, triggers: [expecting('hallway', 'no_motion')] }]);

	await fireEvent.click(button('Edit Night light'));
	expect(minutes().value).toBe('0');
	expect(choose('Trigger').value).toBe('sensor');
	expect(choose('Sensor').selectedOptions[0].text).toBe('Hallway stops detecting motion');
	await fireEvent.change(choose('Sensor'), { target: { value: choose('Sensor').options[1].value } });
	await fireEvent.click(button('Save automation'));

	expect(sentAutomation().triggers).toEqual([expecting('front-door', 'closed')]);
});

test('sensors are offered as triggers only in a home that has one', async () => {
	render(Dashboard);
	await serverShows([]);
	await fireEvent.click(button('Add an automation'));
	const offered = () => [...choose('Trigger').options].map((option) => option.text);
	expect(offered()).toEqual(['A button press', 'A time of day', 'Sunrise or sunset']);

	await serverShowsSensors([]);
	expect(offered()).toEqual(['A button press', 'A sensor', 'A time of day', 'Sunrise or sunset']);
});

const measuring = [
	{ id: 'bedroom', name: 'Bedroom', kind: 'climate', levels: { humidity: 45, temperature: null } },
	{ ...sensors[0], levels: { battery: 90 } }
];

async function serverShowsLevels(automations: object[]) {
	const data = JSON.stringify({ devices: [...devices, ...measuring], automations, scenes: [] });
	FakeSocket.latest.onmessage!({ data });
	await tick();
}

const crossing = (device: string, measure: string, crossing: string, threshold: number) => ({
	type: 'level',
	device,
	measure,
	crossing,
	threshold
});

test('automations started by a level are told as sentences', async () => {
	render(Dashboard);
	const triggers = [
		crossing('bedroom', 'temperature', 'above', 25.5),
		crossing('front-door', 'battery', 'below', 15)
	];
	await serverShowsLevels([{ ...turnOnKitchen, triggers }]);

	expect(
		section().getByText(
			'When Bedroom temperature rises above 25.5 °C or when Front door battery falls below 15%, turn on Kitchen'
		)
	).toBeTruthy();
});

test('an automation can start from a level crossing a threshold', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(turnOnKitchen), { status: 201 }));
	render(Dashboard);
	await serverShowsLevels([]);
	await fireEvent.click(button('Add an automation'));

	await fireEvent.change(choose('Trigger'), { target: { value: 'level' } });
	const offered = [...choose('Level').options].map((option) => option.text);
	expect(offered).toEqual(['Bedroom temperature', 'Bedroom humidity', 'Front door battery']);
	expect(choose('Crossing').value).toBe('above');
	const threshold = section().getByRole<HTMLInputElement>('spinbutton', { name: 'Threshold' });
	expect(threshold.value).toBe('');
	await fireEvent.input(threshold, { target: { value: '25.5' } });
	await fireEvent.click(button('Save automation'));
	expect(sentAutomation().triggers).toEqual([crossing('bedroom', 'temperature', 'above', 25.5)]);
});

test('changing an automation starts from the level and threshold it expects', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(turnOnKitchen)));
	render(Dashboard);
	await serverShowsLevels([{ ...turnOnKitchen, triggers: [crossing('front-door', 'battery', 'below', 15)] }]);

	await fireEvent.click(button('Edit Night light'));
	expect(choose('Trigger').value).toBe('level');
	expect(choose('Level').selectedOptions[0].text).toBe('Front door battery');
	expect(choose('Crossing').value).toBe('below');
	expect(section().getByRole<HTMLInputElement>('spinbutton', { name: 'Threshold' }).value).toBe('15');
	await fireEvent.change(choose('Level'), { target: { value: choose('Level').options[1].value } });
	await fireEvent.click(button('Save automation'));

	expect(sentAutomation().triggers).toEqual([crossing('bedroom', 'humidity', 'below', 15)]);
});

test('levels are offered as triggers only in a home that measures some', async () => {
	render(Dashboard);
	await serverShowsSensors([]);
	await fireEvent.click(button('Add an automation'));
	const offered = () => [...choose('Trigger').options].map((option) => option.text);
	expect(offered()).not.toContain('A level');

	await serverShowsLevels([]);
	expect(offered()).toEqual([
		'A button press',
		'A sensor',
		'A level',
		'A time of day',
		'Sunrise or sunset'
	]);
});

const reports = (device: string, reading: string) => ({ type: 'sensor', device, reading });
const isAt = (device: string, measure: string, side: string, threshold: number) => ({
	type: 'level',
	device,
	measure,
	side,
	threshold
});

test('conditions on sensors and levels are told as sentences', async () => {
	render(Dashboard);
	const conditions = [
		reports('front-door', 'open'),
		reports('front-door', 'closed'),
		reports('hallway', 'motion'),
		reports('hallway', 'no_motion'),
		isAt('bedroom', 'temperature', 'below', 18),
		isAt('front-door', 'battery', 'above', 20)
	];
	const data = JSON.stringify({
		devices: [...devices, ...sensors, measuring[0]],
		automations: [{ ...turnOnKitchen, conditions }], scenes: []
	});
	FakeSocket.latest.onmessage!({ data });
	await tick();

	expect(
		section().getByText(
			/, only if Front door is open, only if Front door is closed, only if Hallway detects motion, only if Hallway detects no motion, only if Bedroom temperature is below 18 °C, only if Front door battery is above 20%$/
		)
	).toBeTruthy();
});

test('an automation can check a sensor and a level', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(turnOnKitchen), { status: 201 }));
	render(Dashboard);
	await serverShowsLevels([]);
	await fireEvent.click(button('Add an automation'));
	expect(section().queryByRole('combobox', { name: 'Expected report' })).toBeNull();
	expect(section().queryByRole('combobox', { name: 'Checked level' })).toBeNull();

	await fireEvent.click(check('Only if a sensor reports'));
	const expected = [...choose('Expected report').options].map((option) => option.text);
	expect(expected).toEqual(['Front door is open', 'Front door is closed']);
	await fireEvent.change(choose('Expected report'), { target: { value: choose('Expected report').options[1].value } });
	await fireEvent.click(check('Only if a level is'));
	const offered = [...choose('Checked level').options].map((option) => option.text);
	expect(offered).toEqual(['Bedroom temperature', 'Bedroom humidity', 'Front door battery']);
	expect(choose('Side').value).toBe('above');
	const limit = section().getByRole<HTMLInputElement>('spinbutton', { name: 'Limit' });
	expect(limit.value).toBe('');
	await fireEvent.change(choose('Side'), { target: { value: 'below' } });
	await fireEvent.input(limit, { target: { value: '18.5' } });
	await fireEvent.click(button('Save automation'));

	expect(sentAutomation().conditions).toEqual([
		reports('front-door', 'closed'),
		isAt('bedroom', 'temperature', 'below', 18.5)
	]);
});

test('changing an automation starts from the sensor and level it checks', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(turnOnKitchen)));
	render(Dashboard);
	const conditions = [reports('front-door', 'closed'), isAt('front-door', 'battery', 'below', 15)];
	await serverShowsLevels([{ ...turnOnKitchen, conditions }]);

	await fireEvent.click(button('Edit Night light'));
	expect(check('Only if a sensor reports').checked).toBe(true);
	expect(choose('Expected report').selectedOptions[0].text).toBe('Front door is closed');
	expect(check('Only if a level is').checked).toBe(true);
	expect(choose('Checked level').selectedOptions[0].text).toBe('Front door battery');
	expect(choose('Side').value).toBe('below');
	expect(section().getByRole<HTMLInputElement>('spinbutton', { name: 'Limit' }).value).toBe('15');
	await fireEvent.click(button('Save automation'));
	expect(sentAutomation().conditions).toEqual(conditions);
});

test('sensors and levels can be checked only in a home that has some', async () => {
	render(Dashboard);
	await serverShows([]);
	await fireEvent.click(button('Add an automation'));
	expect(section().queryByRole('checkbox', { name: 'Only if a sensor reports' })).toBeNull();
	expect(section().queryByRole('checkbox', { name: 'Only if a level is' })).toBeNull();
	await serverShowsLevels([]);
	expect(check('Only if a sensor reports').checked).toBe(false);
	expect(check('Only if a level is').checked).toBe(false);
});

const lasting = (device: string, reading: string, minutes: number) => ({ type: 'lasting', device, reading, minutes });

test('automations started by a duration are told as sentences', async () => {
	render(Dashboard);
	const triggers = [
		lasting('front-door', 'open', 10),
		lasting('front-door', 'closed', 1),
		lasting('hallway', 'motion', 2),
		lasting('hallway', 'no_motion', 5)
	];
	await serverShowsSensors([{ ...turnOnKitchen, triggers }]);

	expect(
		section().getByText(
			'When Front door has been open for 10 minutes or when Front door has been closed for 1 minute ' +
				'or when Hallway has detected motion for 2 minutes ' +
				'or when Hallway has detected no motion for 5 minutes, turn on Kitchen'
		)
	).toBeTruthy();
});

const minutes = () => section().getByRole<HTMLInputElement>('spinbutton', { name: 'For minutes (0: at once)' });

test('an automation can wait until what a sensor reports has lasted', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(turnOnKitchen), { status: 201 }));
	render(Dashboard);
	await serverShowsSensors([]);
	await fireEvent.click(button('Add an automation'));

	await fireEvent.change(choose('Trigger'), { target: { value: 'sensor' } });
	expect(minutes().value).toBe('0');
	await fireEvent.input(minutes(), { target: { value: '10' } });
	await fireEvent.click(button('Save automation'));
	expect(sentAutomation().triggers).toEqual([lasting('front-door', 'open', 10)]);
});

test('changing an automation starts from the duration it waits for', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(turnOnKitchen)));
	render(Dashboard);
	await serverShowsSensors([{ ...turnOnKitchen, triggers: [lasting('hallway', 'no_motion', 5)] }]);

	await fireEvent.click(button('Edit Night light'));
	expect(choose('Trigger').value).toBe('sensor');
	expect(choose('Sensor').selectedOptions[0].text).toBe('Hallway stops detecting motion');
	expect(minutes().value).toBe('5');
	await fireEvent.input(minutes(), { target: { value: '' } });
	await fireEvent.click(button('Save automation'));
	expect(sentAutomation().triggers).toEqual([expecting('hallway', 'no_motion')]);
});

test('alerts are told in the sentence of their automation', async () => {
	render(Dashboard);
	const alert = 'Someone rings';
	await serverShows([
		{ ...turnOnKitchen, action: { ...turnOnKitchen.action, alert } },
		{ ...turnOnKitchen, id: 2, action: { ...turnOnKitchen.action, devices: [], alert } }
	]);
	expect(
		section().getByText('When Hall button gets a double press, turn on Kitchen and send “Someone rings”')
	).toBeTruthy();
	expect(section().getByText('When Hall button gets a double press, send “Someone rings”')).toBeTruthy();
});

const alertField = () => section().getByRole<HTMLInputElement>('textbox', { name: 'Alert on the phones (optional)' });

test('an automation can send an alert, changed or removed later', async () => {
	fetchMock.mockImplementation(async () => new Response(JSON.stringify(turnOnKitchen)));
	render(Dashboard);
	await serverShows([]);
	await fireEvent.click(button('Add an automation'));
	expect(alertField().value).toBe('');
	await fireEvent.input(alertField(), { target: { value: 'Someone rings' } });
	await fireEvent.click(button('Save automation'));
	expect(sentAutomation().action).toEqual({ devices: [], command: { type: 'turn_on' }, alert: 'Someone rings' });

	const action = { ...turnOnKitchen.action, alert: 'Someone rings' };
	await serverShows([{ ...turnOnKitchen, action }]);
	await fireEvent.click(button('Edit Night light'));
	expect(alertField().value).toBe('Someone rings');
	await fireEvent.input(alertField(), { target: { value: '' } });
	await fireEvent.click(button('Save automation'));
	expect(sentAutomation().action).toEqual(turnOnKitchen.action);
});

test('the minutes of a sensor are forgotten once a button is chosen instead', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(turnOnKitchen), { status: 201 }));
	render(Dashboard);
	await serverShowsSensors([]);
	await fireEvent.click(button('Add an automation'));

	await fireEvent.change(choose('Trigger'), { target: { value: 'sensor' } });
	await fireEvent.input(minutes(), { target: { value: '10' } });
	await fireEvent.change(choose('Trigger'), { target: { value: 'press' } });
	await fireEvent.click(button('Save automation'));
	expect(sentAutomation().triggers).toEqual([{ type: 'press', device: 'hall-button', press: 'short' }]);
});

const house = [
	...devices,
	{ id: 'kettle', name: 'Kettle', kind: 'plug', on: false, reportedAt: 0 },
	{ id: 'shutters', name: 'Shutters', kind: 'cover', open: true, position: 40, reportedAt: 0 },
	{ id: 'heating', name: 'Heating', kind: 'thermostat', target: 19, reportedAt: 0 }
];

async function houseShows(automations: object[]) {
	FakeSocket.latest.onmessage!({ data: JSON.stringify({ devices: house, automations, scenes: [], alerts: true }) });
	await tick();
}

const doing = (device: string, command: object, id = 1) => ({
	...turnOnKitchen,
	id,
	action: { devices: [device], command }
});

const sharedNumber = (name: string) => section().getByRole<HTMLInputElement>('spinbutton', { name });

test('commands to plugs, covers and thermostats are told as sentences', async () => {
	render(Dashboard);
	await houseShows([
		doing('kettle', { type: 'turn_on' }, 1),
		doing('shutters', { type: 'open' }, 2),
		doing('shutters', { type: 'close' }, 3),
		doing('shutters', { type: 'stop' }, 4),
		doing('shutters', { type: 'set_position', percent: 30 }, 5),
		doing('heating', { type: 'set_target', target: 19.5 }, 6)
	]);
	for (const told of [
		'turn on Kettle',
		'open Shutters',
		'close Shutters',
		'stop Shutters',
		'move Shutters to 30%',
		'set Heating to 19.5 °C'
	]) {
		expect(section().getByText(`When Hall button gets a double press, ${told}`)).toBeTruthy();
	}
});

test('each command offers the devices that take it', async () => {
	fetchMock.mockImplementation(async () => new Response(JSON.stringify(turnOnKitchen)));
	render(Dashboard);
	await houseShows([]);
	await fireEvent.click(button('Add an automation'));
	const names = () => lights().getAllByRole('checkbox').map((box) => box.parentElement!.textContent!.trim());
	expect([...choose('Command').options].map((option) => option.textContent)).toEqual([
		'Turn on',
		'Turn off',
		'Set the brightness',
		'Brighten',
		'Dim',
		'Open',
		'Close',
		'Stop',
		'Move to a position',
		'Set the temperature'
	]);
	for (const [type, expected] of [
		['turn_on', ['Kitchen', 'Living room', 'Kettle']],
		['turn_off', ['Kitchen', 'Living room', 'Kettle']],
		['set_brightness', ['Kitchen', 'Living room']],
		['brighten', ['Kitchen', 'Living room']],
		['dim', ['Kitchen', 'Living room']],
		['open', ['Shutters']],
		['close', ['Shutters']],
		['stop', ['Shutters']],
		['set_position', ['Shutters']],
		['set_target', ['Heating']]
	] as const) {
		await fireEvent.change(choose('Command'), { target: { value: type } });
		expect(names()).toEqual(expected);
	}

	expect(sharedNumber('Temperature').value).toBe('20');
	expect([sharedNumber('Temperature').min, sharedNumber('Temperature').max]).toEqual(['5', '35']);
	await fireEvent.input(sharedNumber('Temperature'), { target: { value: '16.5' } });
	await fireEvent.click(check('Heating'));
	await fireEvent.click(button('Save automation'));
	expect(sentAutomation().action).toEqual({ devices: ['heating'], command: { type: 'set_target', target: 16.5 } });
});

test('commands of a home with only lights are the ones lights take', async () => {
	render(Dashboard);
	await serverShows([]);
	await fireEvent.click(button('Add an automation'));
	expect([...choose('Command').options].map((option) => option.value)).toEqual([
		'turn_on',
		'turn_off',
		'set_brightness',
		'brighten',
		'dim'
	]);
	expect(section().queryByRole('spinbutton')).toBeNull();
});

test('a home without lights still offers their commands, so an automation can only send an alert', async () => {
	render(Dashboard);
	const data = JSON.stringify({ devices: [devices[0]], automations: [], scenes: [], alerts: true });
	FakeSocket.latest.onmessage!({ data });
	await tick();
	await fireEvent.click(button('Add an automation'));
	expect([...choose('Command').options].map((option) => option.value)).toEqual([
		'turn_on',
		'turn_off',
		'set_brightness',
		'brighten',
		'dim'
	]);
});

test('a condition can check a plug, but no other kind of device', async () => {
	render(Dashboard);
	await houseShows([]);
	await fireEvent.click(button('Add an automation'));
	await fireEvent.click(check('Only if a light or plug is'));
	expect([...choose('Checked light or plug').options].map((option) => option.value)).toEqual([
		'kitchen',
		'living-room',
		'kettle'
	]);
});

test('changing an automation starts from the position or temperature it sets', async () => {
	fetchMock.mockImplementation(async () => new Response(JSON.stringify(turnOnKitchen)));
	render(Dashboard);
	const move = { type: 'set_position', percent: 30 };
	await houseShows([doing('shutters', move)]);
	await fireEvent.click(button('Edit Night light'));
	expect(sharedNumber('Position').value).toBe('30');
	expect(sharedNumber('Position').min).toBe('0');
	expect(checkedLights()).toEqual(['Shutters']);
	await fireEvent.click(button('Save automation'));
	expect(sentAutomation().action).toEqual({ devices: ['shutters'], command: move });

	const warm = { type: 'set_target', target: 21.5 };
	await houseShows([doing('heating', warm)]);
	await fireEvent.click(button('Edit Night light'));
	expect(sharedNumber('Temperature').value).toBe('21.5');
	await fireEvent.change(choose('Command'), { target: { value: 'set_brightness' } });
	expect(sharedNumber('Brightness').value).toBe('100');
	expect(sharedNumber('Brightness').min).toBe('1');
	await fireEvent.change(choose('Command'), { target: { value: 'set_position' } });
	expect(sharedNumber('Position').value).toBe('100');
});

test('an automation can apply a scene, on its own or not', async () => {
	fetchMock.mockImplementation(async () => new Response(JSON.stringify(turnOnKitchen)));
	const steps = [{ device: 'kitchen', command: { type: 'turn_off' } }];
	const scenes = [
		{ id: 4, name: 'Evening', steps },
		{ id: 7, name: 'Night', steps }
	];
	const applying = { ...turnOnKitchen, action: { devices: [], command: { type: 'turn_on' }, scene: 7 } };
	const both = { ...turnOnKitchen, id: 2, name: 'Both', action: { ...turnOnKitchen.action, scene: 4 } };
	render(Dashboard);
	const data = JSON.stringify({ devices, automations: [applying, both], scenes, alerts: false });
	FakeSocket.latest.onmessage!({ data });
	await tick();
	expect(section().getByText('When Hall button gets a double press, apply Night')).toBeTruthy();
	expect(section().getByText('When Hall button gets a double press, turn on Kitchen and apply Evening')).toBeTruthy();

	await fireEvent.click(button('Edit Night light'));
	const scene = () => choose('Scene (optional)');
	expect([...scene().options].map((option) => option.textContent)).toEqual(['None', 'Evening', 'Night']);
	expect(scene().value).toBe('7');
	await fireEvent.change(scene(), { target: { value: '4' } });
	await fireEvent.click(button('Save automation'));
	expect(sentAutomation().action.scene).toBe(4);

	await vi.waitFor(() => expect(button('Add an automation').disabled).toBe(false));
	await fireEvent.click(button('Add an automation'));
	expect(scene().value).toBe('');
	await fireEvent.click(button('Save automation'));
	expect(sentAutomation().action).not.toHaveProperty('scene');
});

test('a home without scenes offers none to its automations', async () => {
	render(Dashboard);
	await serverShows([]);
	await fireEvent.click(button('Add an automation'));
	expect(section().queryByRole('combobox', { name: 'Scene (optional)' })).toBeNull();
});

test('an automation can brighten or dim a light by a step', async () => {
	fetchMock.mockImplementation(async () => new Response(JSON.stringify(turnOnKitchen)));
	render(Dashboard);
	const dim = { type: 'dim', percent: 15 };
	await houseShows([doing('living-room', dim)]);
	expect(section().getByText('When Hall button gets a double press, dim Living room by 15%')).toBeTruthy();
	await fireEvent.click(button('Edit Night light'));
	expect(sharedNumber('Step in %').value).toBe('15');
	expect(sharedNumber('Step in %').min).toBe('1');

	for (const type of ['brighten', 'dim']) {
		await fireEvent.change(choose('Command'), { target: { value: 'turn_on' } });
		await fireEvent.change(choose('Command'), { target: { value: type } });
		expect(sharedNumber('Step in %').min).toBe('1');
	}
	expect(sharedNumber('Step in %').value).toBe('15');
	await fireEvent.change(choose('Command'), { target: { value: 'brighten' } });
	expect(sharedNumber('Step in %').value).toBe('20');
	await fireEvent.click(button('Save automation'));
	expect(sentAutomation().action).toEqual({ devices: ['living-room'], command: { type: 'brighten', percent: 20 } });

	await houseShows([doing('living-room', dim)]);
	await fireEvent.click(button('Edit Night light'));
	await fireEvent.click(button('Save automation'));
	expect(sentAutomation().action).toEqual({ devices: ['living-room'], command: dim });

	await houseShows([doing('living-room', { type: 'brighten', percent: 20 })]);
	expect(section().getByText('When Hall button gets a double press, brighten Living room by 20%')).toBeTruthy();
});
