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

const devices = [
	{ id: 'button', name: 'Button', kind: 'button', lastPress: null },
	{ id: 'heating', name: 'Heating', kind: 'thermostat', target: 19, reportedAt: 0 },
	{ id: 'kettle', name: 'Kettle', kind: 'plug', on: false, reportedAt: 0 },
	{ id: 'kitchen', name: 'Kitchen', kind: 'light', on: false, brightness: null, reportedAt: 0 },
	{ id: 'lamp', name: 'Lamp', kind: 'light', on: false, brightness: 80, reportedAt: 0 },
	{ id: 'blind', name: 'Blind', kind: 'cover', open: true, position: null, reportedAt: 0 },
	{ id: 'shutters', name: 'Shutters', kind: 'cover', open: true, position: 40, reportedAt: 0 }
];

const evening = {
	id: 3,
	name: 'Evening',
	steps: [
		{ device: 'lamp', command: { type: 'set_brightness', percent: 40 } },
		{ device: 'kitchen', command: { type: 'turn_off' } },
		{ device: 'heating', command: { type: 'set_target', target: 18.5 } }
	]
};

async function serverShows(...scenes: object[]) {
	const data = JSON.stringify({ devices, automations: [], scenes, place: null, alerts: false });
	FakeSocket.latest.onmessage!({ data });
	await tick();
}

const section = () => within(screen.getByRole('region', { name: 'Scenes' }));
const button = (name: string) => section().getByRole<HTMLButtonElement>('button', { name });
const choice = (name: string) => section().getByRole<HTMLSelectElement>('combobox', { name });
const number = (name: string) => section().getByRole<HTMLInputElement>('spinbutton', { name });
const nameField = () => section().queryByRole<HTMLInputElement>('textbox', { name: 'Scene name' });
const choose = (name: string, value: string) => fireEvent.change(choice(name), { target: { value } });
const alert = () => screen.queryByRole('alert')?.textContent;
const succeeds = () => fetchMock.mockImplementation(async () => new Response(JSON.stringify(evening)));
const fails = (message?: string) =>
	fetchMock.mockImplementationOnce(async () => new Response(JSON.stringify({ message }), { status: 422 }));
const sent = () => {
	const [path, request] = fetchMock.mock.lastCall!;
	return [request!.method, path, request!.body && JSON.parse(String(request!.body))];
};

test('scenes are listed with what they do', async () => {
	render(Dashboard);
	await serverShows();
	expect(section().getByText('No scenes yet.')).toBeTruthy();

	const away = { id: 4, name: 'Away', steps: [{ device: 'gone', command: { type: 'turn_off' } }] };
	await serverShows(evening, away);
	expect(section().getByText('Set Lamp to 40%, turn off Kitchen, set Heating to 18.5 °C')).toBeTruthy();
	expect(section().getByText('Turn off gone')).toBeTruthy();
	expect(section().queryByText('No scenes yet.')).toBeNull();
});

test('a scene is applied, one at a time, and a failure is reported until the next try', async () => {
	let answer: (response: Response) => void = () => {};
	fetchMock.mockImplementation(() => new Promise((resolve) => (answer = resolve)));
	render(Dashboard);
	await serverShows(evening);

	await fireEvent.click(button('Apply Evening'));
	expect(sent()).toEqual(['POST', '/api/scenes/3/apply', undefined]);
	expect(button('Apply Evening').disabled).toBe(true);
	answer(new Response(JSON.stringify({ message: 'Lamp did not respond' }), { status: 504 }));
	await vi.waitFor(() => expect(button('Apply Evening').disabled).toBe(false));
	expect(alert()).toBe('Lamp did not respond');

	await fireEvent.click(button('Apply Evening'));
	expect(alert()).toBeUndefined();
});

test('each device offers the commands it takes, and those only read are left out', async () => {
	render(Dashboard);
	await serverShows();
	await fireEvent.click(button('Add a scene'));

	const offered = (name: string) => [...choice(name).options].map((option) => option.value);
	expect(section().queryByRole('combobox', { name: 'Button' })).toBeNull();
	expect(offered('Heating')).toEqual(['', 'set_target']);
	expect(offered('Kettle')).toEqual(['', 'turn_on', 'turn_off']);
	expect(offered('Kitchen')).toEqual(['', 'turn_on', 'turn_off']);
	expect(offered('Lamp')).toEqual(['', 'turn_on', 'turn_off', 'set_brightness']);
	expect(offered('Blind')).toEqual(['', 'open', 'close', 'stop']);
	expect(offered('Shutters')).toEqual(['', 'open', 'close', 'stop', 'set_position']);
	expect(choice('Lamp').value).toBe('');
	expect(choice('Lamp').options[0].textContent).toBe('Leave as it is');
	expect(choice('Lamp').options[3].textContent).toBe('Set the brightness');
});

test('a new scene is sent with the devices it sets, and listed only once the server says so', async () => {
	succeeds();
	render(Dashboard);
	await serverShows();
	await fireEvent.click(button('Add a scene'));
	expect(button('Add a scene').disabled).toBe(true);
	expect(nameField()!.value).toBe('');
	expect(section().queryByRole('spinbutton')).toBeNull();

	await fireEvent.input(nameField()!, { target: { value: 'Morning' } });
	await choose('Kettle', 'turn_on');
	await choose('Lamp', 'set_brightness');
	expect([number('Lamp percentage').value, number('Lamp percentage').min]).toEqual(['100', '1']);
	await fireEvent.input(number('Lamp percentage'), { target: { value: '60' } });
	await choose('Shutters', 'set_position');
	expect([number('Shutters percentage').value, number('Shutters percentage').min]).toEqual(['100', '0']);
	await choose('Heating', 'set_target');
	const { value, min, max } = number('Heating temperature');
	expect([value, min, max]).toEqual(['20', '5', '35']);
	await fireEvent.input(number('Heating temperature'), { target: { value: '21.5' } });
	await fireEvent.click(button('Save scene'));

	const steps = [
		{ device: 'heating', command: { type: 'set_target', target: 21.5 } },
		{ device: 'kettle', command: { type: 'turn_on' } },
		{ device: 'lamp', command: { type: 'set_brightness', percent: 60 } },
		{ device: 'shutters', command: { type: 'set_position', percent: 100 } }
	];
	expect(sent()).toEqual(['POST', '/api/scenes', { name: 'Morning', steps }]);
	await vi.waitFor(() => expect(nameField()).toBeNull());
	expect(section().getByText('No scenes yet.')).toBeTruthy();
	expect(button('Add a scene').disabled).toBe(false);
});

test('changing a scene starts from what it does', async () => {
	succeeds();
	render(Dashboard);
	await serverShows(evening);
	await fireEvent.click(button('Edit scene Evening'));

	expect(nameField()!.value).toBe('Evening');
	expect(number('Lamp percentage').value).toBe('40');
	expect(number('Heating temperature').value).toBe('18.5');
	expect(choice('Kitchen').value).toBe('turn_off');
	expect(choice('Kettle').value).toBe('');

	await choose('Kitchen', '');
	await fireEvent.click(button('Save scene'));
	const steps = [evening.steps[2], evening.steps[0]];
	expect(sent()).toEqual(['PUT', '/api/scenes/3', { name: 'Evening', steps }]);
});

test('a refused scene is reported and stays open, and can be cancelled', async () => {
	render(Dashboard);
	await serverShows();
	await fireEvent.click(button('Add a scene'));
	fails('A scene needs a device');
	await fireEvent.click(button('Save scene'));
	await vi.waitFor(() => expect(alert()).toBe('A scene needs a device'));
	expect(nameField()).toBeTruthy();

	await fireEvent.click(button('Cancel'));
	expect(nameField()).toBeNull();
	expect(fetchMock).toHaveBeenCalledOnce();
});

test('a device that appears while a scene is edited waits for the next edit', async () => {
	render(Dashboard);
	await serverShows();
	await fireEvent.click(button('Add a scene'));
	const porch = { id: 'porch', name: 'Porch', kind: 'plug', on: false, reportedAt: 0 };
	const data = JSON.stringify({ devices: [...devices, porch], automations: [], scenes: [], place: null, alerts: false });
	FakeSocket.latest.onmessage!({ data });
	await tick();
	expect(choice('Lamp')).toBeTruthy();
	expect(section().queryByRole('combobox', { name: 'Porch' })).toBeNull();
});

test('a scene is deleted, unless the server refuses', async () => {
	render(Dashboard);
	await serverShows(evening);
	fails('The automation Night uses this scene');
	await fireEvent.click(button('Delete scene Evening'));
	expect(sent()).toEqual(['DELETE', '/api/scenes/3', undefined]);
	await vi.waitFor(() => expect(alert()).toBe('The automation Night uses this scene'));
});

test.each([
	['Apply Evening', 'Applying the scene failed'],
	['Delete scene Evening', 'Deleting the scene failed'],
	['Save scene', 'Saving the scene failed']
])('a failure of %s without a reason is still told', async (name, message) => {
	render(Dashboard);
	await serverShows(evening);
	for (const open of ['Edit scene Evening', 'Add a scene']) {
		if (name === 'Save scene') await fireEvent.click(button(open));
		fails();
		await fireEvent.click(button(name));
		await vi.waitFor(() => expect(alert()).toBe(message));
		if (name === 'Save scene') await fireEvent.click(button('Cancel'));
	}
});

test('scenes wait for the connection', async () => {
	render(Dashboard);
	await serverShows(evening);
	const names = ['Apply Evening', 'Edit scene Evening', 'Delete scene Evening', 'Add a scene'];
	expect(names.map((name) => button(name).disabled)).toEqual(names.map(() => false));
	await fireEvent.click(button('Edit scene Evening'));
	expect(button('Save scene').disabled).toBe(false);

	FakeSocket.latest.onclose!({ reason: '' });
	await tick();
	const all = [...names, 'Save scene'];
	expect(all.map((name) => button(name).disabled)).toEqual(all.map(() => true));
});

test('saving a scene does not reload the page', async () => {
	succeeds();
	render(Dashboard);
	await serverShows(evening);
	await fireEvent.click(button('Edit scene Evening'));
	expect(await fireEvent.submit(nameField()!.form!)).toBe(false);
});
