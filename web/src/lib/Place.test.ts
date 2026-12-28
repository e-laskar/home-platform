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

const paris = { latitude: 48.8566, longitude: 2.3522, timeZone: 'Europe/Paris' };

async function serverShows(place: object | null) {
	FakeSocket.latest.onmessage!({ data: JSON.stringify({ devices: [], automations: [], scenes: [], place }) });
	await tick();
}

const section = () => within(screen.getByRole('region', { name: 'Location' }));
const field = (name: string) => section().getByRole<HTMLInputElement>('spinbutton', { name });
const timeZone = () => section().getByRole<HTMLInputElement>('textbox', { name: 'Time zone' });
const save = () => section().getByRole<HTMLButtonElement>('button', { name: 'Save location' });

test('the location starts empty, in the time zone of the browser', async () => {
	render(Dashboard);
	await serverShows(null);

	expect(section().getByText('Not set yet: sunrise and sunset need it.')).toBeTruthy();
	expect(field('Latitude').value).toBe('');
	expect(field('Longitude').value).toBe('');
	expect(timeZone().value).toBe(Intl.DateTimeFormat().resolvedOptions().timeZone);
});

test('setting the location sends it, and shows it once the server says so', async () => {
	fetchMock.mockResolvedValue(new Response(JSON.stringify(paris)));
	render(Dashboard);
	await serverShows(null);

	await fireEvent.input(field('Latitude'), { target: { value: '48.8566' } });
	await fireEvent.input(field('Longitude'), { target: { value: '2.3522' } });
	await fireEvent.input(timeZone(), { target: { value: 'Europe/Paris' } });
	await fireEvent.click(save());

	expect(fetchMock.mock.lastCall![0]).toBe('/api/place');
	expect(JSON.parse(String(fetchMock.mock.lastCall![1]!.body))).toEqual(paris);
	await serverShows(paris);
	expect(section().getByText('48.8566, 2.3522 in Europe/Paris')).toBeTruthy();
	expect(field('Latitude').value).toBe('48.8566');
	expect(field('Longitude').value).toBe('2.3522');
	expect(timeZone().value).toBe('Europe/Paris');
});

test('a refused location is reported', async () => {
	fetchMock.mockResolvedValueOnce(new Response('{"message":"Unknown time zone Mars"}', { status: 422 }));
	render(Dashboard);
	await serverShows(paris);

	const pageWouldReload = await fireEvent.submit(save().form!);

	expect(pageWouldReload).toBe(false);
	const alert = await vi.waitFor(() => screen.getByRole('alert'));
	expect(alert.textContent).toBe('Unknown time zone Mars');
	fetchMock.mockResolvedValueOnce(new Response(JSON.stringify(paris)));
	await fireEvent.click(save());
	expect(screen.queryByRole('alert')).toBeNull();
});

test('the location cannot be set while disconnected', async () => {
	render(Dashboard);
	await serverShows(paris);
	expect(save().disabled).toBe(false);

	FakeSocket.latest.onclose!({ reason: '' });
	await tick();

	expect(save().disabled).toBe(true);
});

const locate = () => section().getByRole<HTMLButtonElement>('button', { name: /^(Use my current location|Locating…)$/ });

/** Stands in for the browser's location, which it finds, or fails to, when a test says so. */
function browserLocation(secure = true) {
	const getCurrentPosition = vi.fn<Geolocation['getCurrentPosition']>();
	vi.stubGlobal('isSecureContext', secure);
	vi.stubGlobal('navigator', { geolocation: { getCurrentPosition } });
	return {
		getCurrentPosition,
		finds: (latitude: number, longitude: number) =>
			getCurrentPosition.mock.lastCall![0]({ coords: { latitude, longitude } } as GeolocationPosition),
		fails: async (code: number) => {
			getCurrentPosition.mock.lastCall![1]!({ code } as GeolocationPositionError);
			await tick();
		}
	};
}

test('the location of the browser is saved, to about 10 meters, in its time zone', async () => {
	const browser = browserLocation();
	fetchMock.mockResolvedValue(new Response(JSON.stringify(paris)));
	render(Dashboard);
	await serverShows(null);
	expect(locate().textContent!.trim()).toBe('Use my current location');
	expect(locate().getAttribute('aria-busy')).toBe('false');

	await fireEvent.click(locate());
	expect(locate().textContent!.trim()).toBe('Locating…');
	expect(locate().getAttribute('aria-busy')).toBe('true');
	expect(locate().disabled).toBe(true);
	expect(browser.getCurrentPosition.mock.lastCall![2]).toEqual({ timeout: 20_000 });
	expect(fetchMock).not.toHaveBeenCalled();

	browser.finds(48.856613, -2.352222);
	await vi.waitFor(() => expect(locate().disabled).toBe(false));
	expect(fetchMock.mock.lastCall![0]).toBe('/api/place');
	expect(JSON.parse(String(fetchMock.mock.lastCall![1]!.body))).toEqual({
		latitude: 48.8566,
		longitude: -2.3522,
		timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone
	});
	expect(screen.queryByRole('alert')).toBeNull();
});

test.each([
	[1, 'The browser may not share your location: allow it for this site, then try again'],
	[2, 'The browser could not find your location'],
	[3, 'The browser took too long to find your location']
])('a browser that does not tell its location, with code %i, is reported', async (code, message) => {
	const browser = browserLocation();
	render(Dashboard);
	await serverShows(null);

	await fireEvent.click(locate());
	await browser.fails(code);

	expect(screen.getByRole('alert').textContent).toBe(message);
	expect(fetchMock).not.toHaveBeenCalled();
	expect(locate().disabled).toBe(false);
	await fireEvent.click(locate());
	expect(screen.queryByRole('alert')).toBeNull();
});

test('without HTTPS, the browser is not asked, and the way to do it is told', async () => {
	const browser = browserLocation(false);
	render(Dashboard);
	await serverShows(null);

	await fireEvent.click(locate());

	expect(screen.getByRole('alert').textContent).toBe(
		'Browsers share your location only over HTTPS: open the home at its https:// address'
	);
	expect(browser.getCurrentPosition).not.toHaveBeenCalled();
	expect(locate().disabled).toBe(false);
});

test('the location of the browser cannot be used while disconnected', async () => {
	render(Dashboard);
	await serverShows(paris);
	expect(locate().disabled).toBe(false);

	FakeSocket.latest.onclose!({ reason: '' });
	await tick();

	expect(locate().disabled).toBe(true);
});
