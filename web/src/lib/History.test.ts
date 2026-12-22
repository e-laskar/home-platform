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

const devices = [
	{ id: 'hall-button', name: 'Hall button', kind: 'button', lastPress: null },
	{ id: 'kitchen', name: 'Kitchen', kind: 'light', on: true, brightness: null, reportedAt: 0 },
	{ id: 'living-room', name: 'Living room', kind: 'light', on: true, brightness: 40, reportedAt: 0 }
];

const at = (minute: number) => Date.UTC(2026, 11, 22, 18, minute);
const shownAt = (minute: number) =>
	new Date(at(minute)).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'medium' });

const entries = [
	{
		id: 6,
		device: 'kitchen',
		at: at(5),
		change: { type: 'light', on: true, brightness: null },
		cause: { type: 'automation', id: 3, name: 'Hall light' }
	},
	{ id: 5, device: 'hall-button', at: at(4), change: { type: 'press', press: 'short' }, cause: { type: 'device' } },
	{ id: 4, device: 'hall-button', at: at(3), change: { type: 'press', press: 'double' }, cause: { type: 'device' } },
	{ id: 3, device: 'hall-button', at: at(3), change: { type: 'press', press: 'long' }, cause: { type: 'device' } },
	{
		id: 2,
		device: 'kitchen',
		at: at(2),
		change: { type: 'light', on: false, brightness: null },
		cause: { type: 'device' }
	},
	{
		id: 1,
		device: 'living-room',
		at: at(1),
		change: { type: 'light', on: true, brightness: 40 },
		cause: { type: 'dashboard' }
	},
	{
		id: 0,
		device: 'attic',
		at: at(0),
		change: { type: 'light', on: false, brightness: 100 },
		cause: { type: 'dashboard' }
	}
];

function historyAnswers(...pages: object[][]) {
	for (const page of pages) {
		fetchMock.mockResolvedValueOnce(new Response(JSON.stringify({ entries: page })));
	}
}

async function serverShows() {
	FakeSocket.latest.onmessage!({ data: JSON.stringify({ devices, automations: [], scenes: [], place: null }) });
	await tick();
}

async function settle() {
	await vi.waitFor(() => expect(fetchMock).toHaveBeenCalled());
	for (let i = 0; i < 5; i++) await tick();
}

const history = () => within(screen.getByRole('region', { name: 'History' }));
const lines = () =>
	history()
		.queryAllByRole('listitem')
		.map((item) => item.textContent!.replace(/\s+/g, ' ').trim());
const asked = () => fetchMock.mock.calls.map(([path]) => path);
const deviceChoice = () => history().getByRole<HTMLSelectElement>('combobox', { name: 'Device' });

const link = (name: string) => screen.getByRole('link', { name });

async function openHistory() {
	render(Dashboard);
	await serverShows();
	expect(link('Home').getAttribute('aria-current')).toBe('page');
	expect(link('History').getAttribute('aria-current')).toBeNull();
	expect(await fireEvent.click(link('History'))).toBe(false);
	expect(window.location.hash).toBe('#history');
	await settle();
}

test('the history page tells what happened to each device, newest first, and why', async () => {
	historyAnswers(entries);

	await openHistory();

	expect(screen.queryByRole('switch', { name: 'Kitchen' })).toBeNull();
	expect(screen.getByRole('link', { name: 'History' }).getAttribute('aria-current')).toBe('page');
	expect(screen.getByRole('link', { name: 'Home' }).getAttribute('aria-current')).toBeNull();
	expect(asked()).toEqual(['/api/history']);
	expect(lines()).toEqual([
		`${shownAt(5)} Kitchen turned on by the automation Hall light`,
		`${shownAt(4)} Hall button got a short press at the device`,
		`${shownAt(3)} Hall button got a double press at the device`,
		`${shownAt(3)} Hall button got a long press at the device`,
		`${shownAt(2)} Kitchen turned off at the device`,
		`${shownAt(1)} Living room turned on at 40% from the dashboard`,
		`${shownAt(0)} attic turned off from the dashboard`
	]);
	const time = history().getAllByRole('listitem')[0].querySelector('time')!;
	expect(time.getAttribute('datetime')).toBe('2026-12-22T18:05:00.000Z');
	expect(history().queryByRole('button', { name: 'Show more' })).toBeNull();
});

test('the history of one device is shown once chosen, and of the home again after', async () => {
	historyAnswers([], [entries[1]], entries);
	await openHistory();
	expect(history().getByText('Nothing has happened yet.')).toBeTruthy();
	const options = [...deviceChoice().options].map((option) => [option.value, option.text]);
	expect(options).toEqual([
		['', 'All devices'],
		['hall-button', 'Hall button'],
		['kitchen', 'Kitchen'],
		['living-room', 'Living room']
	]);

	await fireEvent.change(deviceChoice(), { target: { value: 'hall-button' } });
	await settle();
	expect(lines()).toEqual([`${shownAt(4)} Hall button got a short press at the device`]);
	expect(history().queryByText('Nothing has happened yet.')).toBeNull();

	await fireEvent.change(deviceChoice(), { target: { value: '' } });
	await settle();
	expect(asked()).toEqual(['/api/history', '/api/history?device=hall-button', '/api/history']);
	expect(lines()).toHaveLength(entries.length);
});

test('older entries are shown on demand, a page at a time', async () => {
	const page = (first: number) =>
		Array.from({ length: 50 }, (_, index) => ({ ...entries[1], id: first - index }));
	historyAnswers(page(120), page(70), [{ ...entries[1], id: 20 }]);
	await openHistory();
	expect(lines()).toHaveLength(50);

	await fireEvent.click(history().getByRole('button', { name: 'Show more' }));
	await settle();
	expect(lines()).toHaveLength(100);
	await fireEvent.click(history().getByRole('button', { name: 'Show more' }));
	await settle();

	expect(lines()).toHaveLength(101);
	expect(asked()).toEqual(['/api/history', '/api/history?before=71', '/api/history?before=21']);
	expect(history().queryByRole('button', { name: 'Show more' })).toBeNull();
});

test('the older entries of one device are asked of that device', async () => {
	const page = Array.from({ length: 50 }, (_, index) => ({ ...entries[0], id: 90 - index }));
	historyAnswers([], page, []);
	await openHistory();
	await fireEvent.change(deviceChoice(), { target: { value: 'kitchen' } });
	await settle();

	await fireEvent.click(history().getByRole('button', { name: 'Show more' }));
	await settle();

	expect(asked().at(-1)).toBe('/api/history?device=kitchen&before=41');
});

test('the history is asked again when the home changes, keeping only the latest answer', async () => {
	historyAnswers([entries[4]]);
	await openHistory();
	let answerLate!: (response: Response) => void;
	fetchMock.mockReturnValueOnce(new Promise((resolve) => (answerLate = resolve)));
	historyAnswers([entries[0]]);

	await serverShows();
	await serverShows();
	await settle();
	answerLate(new Response(JSON.stringify({ entries: [entries[5]] })));
	await settle();

	expect(asked()).toEqual(['/api/history', '/api/history', '/api/history']);
	expect(lines()).toEqual([`${shownAt(5)} Kitchen turned on by the automation Hall light`]);
});

test('a history that cannot be loaded is said', async () => {
	fetchMock.mockResolvedValueOnce(new Response('{"message":"Storage failed: disk is full"}', { status: 500 }));

	await openHistory();

	expect(screen.getByRole('alert').textContent).toBe('Storage failed: disk is full');
});

test('the home page is shown again from its link, and the history page is opened from its address', async () => {
	window.location.hash = '#history';
	historyAnswers(entries);
	render(Dashboard);
	await serverShows();
	await settle();
	expect(lines()).toHaveLength(entries.length);

	await fireEvent.click(screen.getByRole('link', { name: 'Home' }));
	await tick();

	expect(screen.queryByRole('region', { name: 'History' })).toBeNull();
	expect(screen.getByRole('switch', { name: 'Kitchen' })).toBeTruthy();
	expect(screen.getByRole('link', { name: 'Home' }).getAttribute('aria-current')).toBe('page');
	expect(window.location.hash).toBe('');
});

test('nothing more is offered before the first page arrives', async () => {
	fetchMock.mockReturnValueOnce(new Promise(() => {}));

	await openHistory();

	expect(history().queryByRole('button', { name: 'Show more' })).toBeNull();
});

test('a message is cleared when another page is opened', async () => {
	fetchMock.mockResolvedValueOnce(new Response('{"message":"Storage failed: disk is full"}', { status: 500 }));
	await openHistory();
	expect(screen.getByRole('alert')).toBeTruthy();

	expect(await fireEvent.click(link('Home'))).toBe(false);

	expect(screen.queryByRole('alert')).toBeNull();
});

test('going back and forward in the browser shows the page of the address', async () => {
	historyAnswers(entries);
	render(Dashboard);
	await serverShows();

	window.location.hash = '#history';
	window.dispatchEvent(new HashChangeEvent('hashchange'));
	await settle();
	expect(lines()).toHaveLength(entries.length);

	window.location.hash = '#home';
	window.dispatchEvent(new HashChangeEvent('hashchange'));
	await tick();
	expect(screen.queryByRole('region', { name: 'History' })).toBeNull();
	expect(link('Home').getAttribute('aria-current')).toBe('page');
});

test('closing the dashboard stops following the home and the address', async () => {
	const added = vi.spyOn(window, 'addEventListener');
	const removed = vi.spyOn(window, 'removeEventListener');
	const { unmount } = render(Dashboard);
	const follow = added.mock.calls.find(([type]) => type === 'hashchange')![1];

	unmount();
	FakeSocket.latest.close();
	await vi.advanceTimersByTimeAsync(5000);

	expect(removed).toHaveBeenCalledWith('hashchange', follow);
	expect(FakeSocket.all).toHaveLength(1);
});

test('the history tells what sensors reported', async () => {
	const read = (id: number, reading: string) => ({
		...entries[1],
		id,
		device: 'front-door',
		change: { type: 'reading', reading }
	});
	historyAnswers([read(4, 'open'), read(3, 'closed'), read(2, 'motion'), read(1, 'no_motion')]);

	await openHistory();

	expect(lines()).toEqual([
		`${shownAt(4)} front-door opened`,
		`${shownAt(4)} front-door closed`,
		`${shownAt(4)} front-door detected motion`,
		`${shownAt(4)} front-door stopped detecting motion`
	]);
});

test('the history tells the levels devices measured', async () => {
	const measured = (id: number, measure: string, value: number) => ({
		...entries[1],
		id,
		device: 'bedroom',
		change: { type: 'level', measure, value }
	});
	historyAnswers([measured(3, 'temperature', 21.5), measured(2, 'humidity', 45), measured(1, 'battery', 85)]);

	await openHistory();

	expect(lines()).toEqual([
		`${shownAt(4)} bedroom temperature at 21.5 °C`,
		`${shownAt(4)} bedroom humidity at 45%`,
		`${shownAt(4)} bedroom battery at 85%`
	]);
});

test('the history tells what plugs, covers and thermostats did', async () => {
	const cause = { type: 'dashboard' };
	const did = (id: number, change: object) => ({ id, device: 'attic', at: at(id), change, cause });
	historyAnswers([
		did(6, { type: 'plug', on: true }),
		did(5, { type: 'plug', on: false }),
		did(4, { type: 'cover', open: true, position: 40 }),
		did(3, { type: 'cover', open: true, position: null }),
		did(2, { type: 'cover', open: false, position: 0 }),
		did(1, { type: 'thermostat', target: 19.5 })
	]);

	await openHistory();

	expect(lines()).toEqual([
		`${shownAt(6)} attic turned on from the dashboard`,
		`${shownAt(5)} attic turned off from the dashboard`,
		`${shownAt(4)} attic opened at 40% from the dashboard`,
		`${shownAt(3)} attic opened from the dashboard`,
		`${shownAt(2)} attic closed from the dashboard`,
		`${shownAt(1)} attic set to 19.5 °C from the dashboard`
	]);
});
