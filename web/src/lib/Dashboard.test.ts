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

const light = (on: boolean, brightness: number | null = null) => ({
	id: 'kitchen',
	name: 'Kitchen',
	kind: 'light',
	on,
	brightness,
	reportedAt: 0
});

async function serverSays(on: boolean, brightness?: number) {
	const data = JSON.stringify({ devices: [light(on, brightness)], automations: [], scenes: [] });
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
	fetchMock.mockResolvedValue(new Response(JSON.stringify(light(true))));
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
	fetchMock.mockResolvedValue(new Response(JSON.stringify(light(true))));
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

	answer(new Response(JSON.stringify(light(true))));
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

	fetchMock.mockResolvedValueOnce(new Response(JSON.stringify(light(true))));
	await fireEvent.click(kitchen());
	expect(screen.queryByRole('alert')).toBeNull();
});

test('the reason the server gave for closing is shown', async () => {
	render(Dashboard);
	await serverSays(true);

	FakeSocket.latest.onclose!({ reason: 'Storage failed: disk is full' });
	await tick();

	expect(screen.getByRole('status').textContent?.trim()).toBe(
		'Connection lost: Storage failed: disk is full. Showing the last known state.'
	);
});

test('the reason the server gave is shown when the home could not be loaded', async () => {
	render(Dashboard);

	FakeSocket.latest.onclose!({ reason: 'Storage failed: disk is full' });
	await tick();

	expect(screen.getByRole('status').textContent).toBe(
		'Cannot load the home: Storage failed: disk is full'
	);
	expect(screen.queryByText('Connecting…')).toBeNull();
});

test('a lost connection is announced and then recovered', async () => {
	render(Dashboard);
	await serverSays(false);
	expect(screen.queryByText(/Connection lost/)).toBeNull();

	FakeSocket.latest.onclose!({ reason: '' });
	await tick();
	expect(screen.getByRole('status').textContent?.trim()).toBe(
		'Connection lost. Showing the last known state.'
	);
	expect(kitchen().disabled).toBe(true);

	vi.advanceTimersByTime(1000);
	await serverSays(true);
	expect(screen.queryByText(/Connection lost/)).toBeNull();
	expect(kitchen().disabled).toBe(false);
	expectShownAs('On');
});

const slider = () => screen.getByRole<HTMLInputElement>('slider', { name: 'Kitchen brightness' });

test('dimming a light shows the new brightness only once the server confirms', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(light(true, 40))));
	render(Dashboard);
	await serverSays(true, 100);
	expect([slider().min, slider().max, slider().value]).toEqual(['1', '100', '100']);
	expect(screen.getByText('On at 100%')).toBeTruthy();

	await fireEvent.change(slider(), { target: { value: '40' } });
	await vi.advanceTimersByTimeAsync(SETTLE_MS);

	expect(sentCommand()).toBe('{"type":"set_brightness","percent":40}');
	expect(screen.getByText('On at 100%')).toBeTruthy();
	await serverSays(true, 40);
	expect(screen.getByText('On at 40%')).toBeTruthy();
	expect(slider().value).toBe('40');
});

test('the slider goes back if the light does not respond', async () => {
	const body = '{"message":"Kitchen did not respond"}';
	fetchMock.mockResolvedValue(new Response(body, { status: 504 }));
	render(Dashboard);
	await serverSays(true, 100);

	await fireEvent.change(slider(), { target: { value: '40' } });

	await vi.waitFor(() => expect(slider().value).toBe('100'));
	expect(screen.getByRole('alert').textContent).toBe('Kitchen did not respond');
});

test('the slider follows the brightness the light actually chose', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(light(true, 50))));
	render(Dashboard);
	await serverSays(true, 100);

	await fireEvent.change(slider(), { target: { value: '40' } });

	await vi.waitFor(() => expect(slider().value).toBe('50'));
});

test('quick slider moves send only the last brightness, once the slider settles', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(light(true, 70))));
	render(Dashboard);
	await serverSays(true, 100);

	await fireEvent.change(slider(), { target: { value: '30' } });
	await vi.advanceTimersByTimeAsync(SETTLE_MS - 1);
	await fireEvent.change(slider(), { target: { value: '70' } });
	await vi.advanceTimersByTimeAsync(SETTLE_MS - 1);
	expect(fetchMock).not.toHaveBeenCalled();

	await vi.advanceTimersByTimeAsync(1);

	expect(fetchMock).toHaveBeenCalledOnce();
	expect(sentCommand()).toBe('{"type":"set_brightness","percent":70}');
});

test('the brightness sent is where the slider was released, not where a new drag has taken it', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(light(true, 30))));
	render(Dashboard);
	await serverSays(true, 100);

	await fireEvent.change(slider(), { target: { value: '30' } });
	await fireEvent.input(slider(), { target: { value: '59' } });
	await vi.advanceTimersByTimeAsync(SETTLE_MS);

	expect(sentCommand()).toBe('{"type":"set_brightness","percent":30}');
});

test('the slider cannot be used while disconnected', async () => {
	render(Dashboard);
	await serverSays(true, 100);
	expect(slider().disabled).toBe(false);

	FakeSocket.latest.onclose!({ reason: '' });
	await tick();

	expect(slider().disabled).toBe(true);
});

test('a light that cannot be dimmed has no slider', async () => {
	render(Dashboard);
	await serverSays(true);

	expect(screen.queryByRole('slider')).toBeNull();
	expectShownAs('On');
});

test.each([
	['is turned off', () => serverSays(false, 100)],
	['loses the connection', async () => FakeSocket.latest.onclose!({ reason: '' })],
	['is no longer listed', async () => FakeSocket.latest.onmessage!({ data: '{"devices":[],"automations":[]}' })]
])('a pending brightness is dropped if the light %s before the slider settles', async (_, change) => {
	render(Dashboard);
	await serverSays(true, 100);
	await fireEvent.change(slider(), { target: { value: '40' } });

	await change();
	await vi.advanceTimersByTimeAsync(SETTLE_MS);

	expect(fetchMock).not.toHaveBeenCalled();
});

test('the slider cannot be used while the light is off, so it never turns the light on', async () => {
	render(Dashboard);
	await serverSays(false, 100);
	expect(slider().disabled).toBe(true);

	await serverSays(true, 100);

	expect(slider().disabled).toBe(false);
});

test('a dimmable light that is off does not show a brightness', async () => {
	render(Dashboard);
	await serverSays(false, 100);

	expectShownAs('Off');
});

const renameButton = () => screen.getByRole<HTMLButtonElement>('button', { name: 'Rename Kitchen' });
const nameField = () =>
	screen.getByRole<HTMLInputElement>('textbox', { name: 'New name for Kitchen' });

async function rename(name: string) {
	await fireEvent.click(renameButton());
	await fireEvent.input(nameField(), { target: { value: name } });
	await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
}

test('renaming sends the new name and shows it only once the server says so', async () => {
	const pantry = { ...light(false), name: 'Pantry' };
	fetchMock.mockResolvedValue(new Response(JSON.stringify(pantry)));
	render(Dashboard);
	await serverSays(false);
	expect(screen.queryByRole('textbox', { name: 'New name for Kitchen' })).toBeNull();
	await fireEvent.click(renameButton());
	expect(nameField().value).toBe('Kitchen');

	await fireEvent.input(nameField(), { target: { value: 'Pantry' } });
	await fireEvent.click(screen.getByRole('button', { name: 'Save' }));

	expect(fetchMock.mock.lastCall![0]).toBe('/api/devices/kitchen/name');
	expect(fetchMock.mock.lastCall![1]!.body).toBe('{"name":"Pantry"}');
	await vi.waitFor(() => expect(screen.queryByRole('textbox', { name: 'New name for Kitchen' })).toBeNull());
	expect(screen.getByText('Kitchen')).toBeTruthy();
	FakeSocket.latest.onmessage!({ data: JSON.stringify({ devices: [pantry], automations: [], scenes: [] }) });
	await tick();
	expect(screen.getByText('Pantry')).toBeTruthy();
});

test('a refused name is reported and the field stays open to correct it', async () => {
	const body = '{"message":"A name must have between 1 and 40 characters"}';
	fetchMock.mockResolvedValueOnce(new Response(body, { status: 422 }));
	render(Dashboard);
	await serverSays(false);

	await rename('   ');

	const alert = await vi.waitFor(() => screen.getByRole('alert'));
	expect(alert.textContent).toBe('A name must have between 1 and 40 characters');
	expect(nameField().value).toBe('   ');

	fetchMock.mockResolvedValueOnce(new Response(JSON.stringify(light(false))));
	const pageWouldReload = await fireEvent.submit(nameField().form!);
	expect(pageWouldReload).toBe(false);
	expect(screen.queryByRole('alert')).toBeNull();
});

test('cancelling a rename sends nothing and shows the name again', async () => {
	render(Dashboard);
	await serverSays(false);
	await fireEvent.click(renameButton());
	await fireEvent.input(nameField(), { target: { value: 'Pantry' } });

	await fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));

	expect(fetchMock).not.toHaveBeenCalled();
	expect(screen.queryByRole('textbox', { name: 'New name for Kitchen' })).toBeNull();
	expect(screen.getByText('Kitchen')).toBeTruthy();
});

test('a light cannot be renamed while disconnected', async () => {
	render(Dashboard);
	await serverSays(false);
	expect(renameButton().disabled).toBe(false);

	FakeSocket.latest.onclose!({ reason: '' });
	await tick();

	expect(renameButton().disabled).toBe(true);
});

const hallButton = (lastPress: { press: string; at: number } | null) => ({
	id: 'hall-button',
	name: 'Hall button',
	kind: 'button',
	lastPress
});

async function serverShows(...devices: object[]) {
	FakeSocket.latest.onmessage!({ data: JSON.stringify({ devices, automations: [], scenes: [] }) });
	await tick();
}

const pressButton = (press: string) =>
	screen.getByRole<HTMLButtonElement>('button', { name: `${press} press on Hall button` });

test('a button shows how and when it was last pressed', async () => {
	render(Dashboard);
	await serverShows(hallButton(null));
	expect(screen.getByText('Never pressed')).toBeTruthy();
	expect(screen.queryByRole('switch')).toBeNull();

	const at = new Date(2026, 11, 21, 9, 5, 3).getTime();
	for (const [press, shown] of [
		['short', 'Short press at 09:05:03'],
		['double', 'Double press at 09:05:03'],
		['long', 'Long press at 09:05:03']
	]) {
		await serverShows(hallButton({ press, at }));
		expect(screen.getByText(shown)).toBeTruthy();
	}

	await serverShows(hallButton({ press: 'short', at: new Date(2026, 11, 21, 14, 32, 45).getTime() }));
	expect(screen.getByText('Short press at 14:32:45')).toBeTruthy();
});

test('pressing a simulated button shows the press only once the server says so', async () => {
	fetchMock.mockResolvedValue(new Response(null, { status: 204 }));
	render(Dashboard);
	await serverShows(hallButton(null), light(false));

	for (const press of ['Short', 'Double', 'Long']) {
		await fireEvent.click(pressButton(press));
		expect(fetchMock.mock.lastCall![0]).toBe('/api/simulator/hall-button');
		expect(sentCommand()).toBe(`{"type":"press","press":"${press.toLowerCase()}"}`);
	}

	expect(screen.getByText('Never pressed')).toBeTruthy();
	expect(screen.queryByRole('alert')).toBeNull();
});

test('a press that fails is reported, and the next one clears the report', async () => {
	fetchMock.mockResolvedValueOnce(new Response(null, { status: 404 }));
	render(Dashboard);
	await serverShows(hallButton(null));

	await fireEvent.click(pressButton('Short'));

	const alert = await vi.waitFor(() => screen.getByRole('alert'));
	expect(alert.textContent).toBe('The press failed');

	fetchMock.mockResolvedValueOnce(new Response(null, { status: 204 }));
	await fireEvent.click(pressButton('Short'));
	expect(screen.queryByRole('alert')).toBeNull();
});

test('a button cannot be pressed while disconnected, but still shows its last press', async () => {
	render(Dashboard);
	await serverShows(hallButton(null));
	expect(pressButton('Long').disabled).toBe(false);

	FakeSocket.latest.onclose!({ reason: '' });
	await tick();

	for (const press of ['Short', 'Double', 'Long']) {
		expect(pressButton(press).disabled).toBe(true);
	}
	expect(screen.getByText('Never pressed')).toBeTruthy();
});

test('a button can be renamed like a light', async () => {
	const porch = { ...hallButton(null), name: 'Porch button' };
	fetchMock.mockResolvedValue(new Response(JSON.stringify(porch)));
	render(Dashboard);
	await serverShows(hallButton(null));

	await fireEvent.click(screen.getByRole('button', { name: 'Rename Hall button' }));
	const field = screen.getByRole<HTMLInputElement>('textbox', { name: 'New name for Hall button' });
	await fireEvent.input(field, { target: { value: 'Porch button' } });
	await fireEvent.click(screen.getByRole('button', { name: 'Save' }));

	expect(fetchMock.mock.lastCall![0]).toBe('/api/devices/hall-button/name');
	await serverShows(porch);
	expect(screen.getByText('Porch button')).toBeTruthy();
});

const sensor = (name: string, kind: string, lastReading: { reading: string; at: number } | null) => ({
	id: name.toLowerCase(),
	name,
	kind,
	lastReading
});

test('a sensor shows what it last reported and since when, and nothing to press', async () => {
	render(Dashboard);
	await serverShows(sensor('Door', 'contact', null), sensor('Hallway', 'motion', null));
	expect(screen.getAllByText('Nothing reported yet')).toHaveLength(2);
	expect(screen.queryByRole('switch')).toBeNull();
	expect(screen.getAllByRole('button', { name: /^(Rename|Move) (Door|Hallway)/ })).toHaveLength(4);
	expect(screen.queryByRole('button', { name: / press on / })).toBeNull();
	expect(screen.queryByRole('button', { name: /press/ })).toBeNull();

	const at = new Date(2026, 11, 21, 9, 5, 3).getTime();
	const since = new Date(at).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
	for (const [kind, reading, shown] of [
		['contact', 'open', 'Open'],
		['contact', 'closed', 'Closed'],
		['motion', 'motion', 'Motion'],
		['motion', 'no_motion', 'No motion']
	]) {
		await serverShows(sensor('Sensor', kind, { reading, at }));
		expect(screen.getByText(`${shown} since ${since}`)).toBeTruthy();
	}
});

test('a sensor can be renamed, and a refused name is reported', async () => {
	fetchMock.mockResolvedValue(new Response(null, { status: 500 }));
	render(Dashboard);
	await serverShows(sensor('Door', 'contact', null));

	await fireEvent.click(screen.getByRole('button', { name: 'Rename Door' }));
	await fireEvent.click(screen.getByRole('button', { name: 'Save' }));

	const alert = await vi.waitFor(() => screen.getByRole('alert'));
	expect(alert.textContent).toBe('The rename failed');
	FakeSocket.latest.onclose!({ reason: '' });
	await tick();
	expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Rename Door' }).disabled).toBe(true);
});

test('a device shows the levels it measures, temperature first, and which are unknown', async () => {
	render(Dashboard);
	const levels = { battery: 90, humidity: null, temperature: -3.5 };
	await serverShows({ id: 'bedroom', name: 'Bedroom', kind: 'climate', levels });

	const shown = () => screen.getAllByText(/^(Temperature|Humidity|Battery):/).map((level) => level.textContent);
	expect(shown()).toEqual(['Temperature: -3.5 °C', 'Humidity: not reported yet', 'Battery: 90%']);
	expect(screen.getByRole('button', { name: 'Rename Bedroom' })).toBeTruthy();
	expect(screen.queryByText('Nothing reported yet')).toBeNull();

	await serverShows({ ...sensor('Door', 'contact', null), levels: { battery: 0 } });
	expect(shown()).toEqual(['Battery: 0%']);
	expect(screen.getByText('Nothing reported yet')).toBeTruthy();
	await serverShows(sensor('Door', 'contact', null));
	expect(screen.queryByText(/Battery/)).toBeNull();
});

test('a refused name for a climate sensor is reported', async () => {
	fetchMock.mockResolvedValue(new Response(null, { status: 500 }));
	render(Dashboard);
	await serverShows({ id: 'bedroom', name: 'Bedroom', kind: 'climate', levels: { humidity: 45 } });

	await fireEvent.click(screen.getByRole('button', { name: 'Rename Bedroom' }));
	await fireEvent.click(screen.getByRole('button', { name: 'Save' }));

	const alert = await vi.waitFor(() => screen.getByRole('alert'));
	expect(alert.textContent).toBe('The rename failed');
});
