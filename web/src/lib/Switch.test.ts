import { cleanup, fireEvent, render, screen, within } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import Dashboard from './Dashboard.svelte';
import { FakeSocket, fetchMock, installFakes, removeFakes } from './testing';

beforeEach(() => {
	installFakes();
	window.location.hash = '';
});
afterEach(() => {
	cleanup();
	removeFakes();
	window.location.hash = '';
});

const hallSwitch = {
	id: 'hall-switch',
	name: 'Hall switch',
	kind: 'button',
	lastPress: null as object | null,
	buttons: ['On', 'Off']
};
const devices = [
	{ id: 'hall-button', name: 'Hall button', kind: 'button', lastPress: null },
	hallSwitch,
	{ id: 'kitchen', name: 'Kitchen', kind: 'light', on: false, brightness: null, reportedAt: 0 },
	{ ...hallSwitch, id: 'porch-switch', name: 'Porch switch', buttons: ['Up', 'Down'] }
];
const leaving = {
	id: 1,
	name: 'Leaving',
	triggers: [{ type: 'press', device: 'hall-switch', button: 'Off', press: 'long' }],
	action: { devices: ['kitchen'], command: { type: 'turn_off' } },
	conditions: []
};

async function serverShows(shown: object[], automations: object[] = []) {
	FakeSocket.latest.onmessage!({ data: JSON.stringify({ devices: shown, automations, scenes: [] }) });
	await tick();
}

const section = () => within(screen.getByRole('region', { name: 'Automations' }));
const choose = (name: string) => section().getByRole<HTMLSelectElement>('combobox', { name });
const offered = (name: string) => [...choose(name).options].map((option) => option.text);
const change = (name: string, value: string) => fireEvent.change(choose(name), { target: { value } });
const sentTriggers = () => JSON.parse(String(fetchMock.mock.lastCall![1]!.body)).triggers;

test('a switch shows its buttons, each with a short and a long press', async () => {
	fetchMock.mockResolvedValue(new Response(null, { status: 204 }));
	render(Dashboard);
	await serverShows([hallSwitch]);

	const labels = screen
		.getAllByRole('button', { name: / press on / })
		.map((button) => button.getAttribute('aria-label'));
	expect(labels).toEqual([
		'Short press on On of Hall switch',
		'Long press on On of Hall switch',
		'Short press on Off of Hall switch',
		'Long press on Off of Hall switch'
	]);

	await fireEvent.click(screen.getByRole('button', { name: 'Long press on Off of Hall switch' }));
	expect(fetchMock.mock.lastCall![0]).toBe('/api/simulator/hall-switch');
	expect(fetchMock.mock.lastCall![1]!.body).toBe('{"type":"press","press":"long","button":"Off"}');

	const long = () => screen.getByRole<HTMLButtonElement>('button', { name: 'Long press on Off of Hall switch' });
	expect(long().disabled).toBe(false);
	FakeSocket.latest.onclose!({ reason: '' });
	await tick();
	expect(long().disabled).toBe(true);
});

test('a switch shows which button was pressed last', async () => {
	render(Dashboard);
	const at = new Date(2026, 11, 21, 9, 5, 3).getTime();
	await serverShows([{ ...hallSwitch, lastPress: { press: 'long', button: 'Off', at } }]);
	expect(screen.getByText('Long press on Off at 09:05:03')).toBeTruthy();
});

test('an automation names the button that starts it', async () => {
	render(Dashboard);
	await serverShows(devices, [leaving]);
	expect(section().getByText('When Off of Hall switch gets a long press, turn off Kitchen')).toBeTruthy();
});

test('an automation starts from one button of a switch, which offers no double press', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(leaving), { status: 201 }));
	render(Dashboard);
	await serverShows(devices);
	await fireEvent.click(section().getByRole('button', { name: 'Add an automation' }));
	expect(section().queryByRole('combobox', { name: 'Which button' })).toBeNull();
	expect(offered('Press')).toEqual(['Short press', 'Double press', 'Long press']);
	await change('Press', 'double');

	await change('Button', 'hall-switch');
	expect(offered('Which button')).toEqual(['On', 'Off']);
	expect(offered('Press')).toEqual(['Short press', 'Long press']);
	expect(choose('Press').value).toBe('short');
	await change('Which button', 'Off');
	await change('Press', 'long');
	await fireEvent.click(section().getByRole('button', { name: 'Save automation' }));
	expect(sentTriggers()).toEqual([{ type: 'press', device: 'hall-switch', button: 'Off', press: 'long' }]);
});

test('choosing another switch starts from its first button and keeps the press', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(leaving)));
	render(Dashboard);
	await serverShows(devices, [leaving]);
	await fireEvent.click(section().getByRole('button', { name: 'Edit Leaving' }));
	expect(choose('Which button').value).toBe('Off');

	await change('Button', 'porch-switch');
	expect(choose('Which button').value).toBe('Up');
	expect(choose('Press').value).toBe('long');
	await change('Button', 'hall-button');
	await change('Press', 'double');
	await fireEvent.click(section().getByRole('button', { name: 'Save automation' }));
	expect(sentTriggers()).toEqual([{ type: 'press', device: 'hall-button', press: 'double' }]);
});

test('the history tells which button was pressed', async () => {
	const entry = {
		id: 1,
		device: 'hall-switch',
		at: 0,
		change: { type: 'press', press: 'long', button: 'Off' },
		cause: { type: 'device' }
	};
	fetchMock.mockResolvedValue(new Response(JSON.stringify({ entries: [entry] })));
	window.location.hash = '#history';
	render(Dashboard);
	await serverShows(devices);
	const line = await vi.waitFor(() => screen.getByRole('listitem'));
	expect(line.textContent).toContain('got a long press on Off');
});
