import { cleanup, fireEvent, render, screen, within } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import type { Sky } from './api';
import Dashboard from './Dashboard.svelte';
import { FakeSocket, fetchMock, installFakes, removeFakes } from './testing';

beforeEach(() => {
	installFakes();
	window.location.hash = '#weather';
});
afterEach(() => {
	cleanup();
	removeFakes();
	window.location.hash = '';
});

const weather = {
	temperature: 7.1,
	feelsLike: 2.9,
	humidity: 79,
	wind: 18.7,
	sky: 'cloudy' as Sky,
	isDay: true,
	days: [
		{ date: '2026-12-28', sky: 'rain', lowest: 4.3, highest: 9.6, rain: 60 },
		{ date: '2026-12-29', sky: 'snow', lowest: -6.4, highest: 0.7, rain: null }
	]
};
const paris = { latitude: 48.8566, longitude: 2.3522, timeZone: 'Europe/Paris' };
const answers = (told: object) => fetchMock.mockImplementation(async () => new Response(JSON.stringify(told)));
const refuses = (body: string) => fetchMock.mockImplementation(async () => new Response(body, { status: 502 }));

async function settle() {
	for (let i = 0; i < 10; i++) await tick();
}

async function serverShows(devices: object[] = [], place: object | null = paris) {
	FakeSocket.latest.onmessage!({ data: JSON.stringify({ devices, automations: [], scenes: [], place }) });
	await settle();
}

const text = (element: Element) => element.textContent!.replace(/\s+/g, ' ').trim();
const outside = () => screen.getByRole('region', { name: 'Outside' });
const lines = (region: string) =>
	within(screen.getByRole('region', { name: region })).queryAllByRole('listitem').map(text);

test('the weather page is opened from the navigation, and left', async () => {
	window.location.hash = '';
	answers(weather);
	render(Dashboard);
	await serverShows();
	const link = (name: string) => screen.getByRole('link', { name });
	expect(link('Weather').getAttribute('aria-current')).toBeNull();
	expect(screen.queryByRole('region', { name: 'Outside' })).toBeNull();
	expect(fetchMock).not.toHaveBeenCalled();

	expect(await fireEvent.click(link('Weather'))).toBe(false);
	expect(window.location.hash).toBe('#weather');
	expect(link('Weather').getAttribute('aria-current')).toBe('page');
	expect(link('Home').getAttribute('aria-current')).toBeNull();
	expect(outside()).toBeTruthy();

	await fireEvent.click(link('Home'));
	expect(window.location.hash).toBe('');
	expect(screen.queryByRole('region', { name: 'Outside' })).toBeNull();
});

test('the weather outside is told, now and for the next days', async () => {
	answers(weather);
	render(Dashboard);
	await serverShows();

	expect(fetchMock.mock.lastCall![0]).toBe('/api/weather');
	expect(fetchMock.mock.lastCall![1]!.method).toBe('GET');
	const told = text(outside());
	expect(told).toContain('☁️ 7.1 °C Cloudy');
	expect(told).toContain('Feels like2.9 °C');
	expect(told).toContain('Humidity79%');
	expect(told).toContain('Wind19 km/h');
	expect(lines('Outside')).toEqual([
		`Monday 🌧️ Rain 60% rain 4° to 10°`,
		`Tuesday 🌨️ Snow -6° to 1°`
	]);
	expect(screen.getByRole('link', { name: 'Open-Meteo.com' })).toBeTruthy();
	expect(screen.queryByRole('status')).toBeNull();
	expect(screen.queryByText('Loading the weather…')).toBeNull();
});

test.each([
	['clear', true, '☀️', 'Clear sky'],
	['clear', false, '🌙', 'Clear sky'],
	['partly_cloudy', false, '⛅', 'Partly cloudy'],
	['fog', true, '🌫️', 'Fog'],
	['storm', true, '⛈️', 'Thunderstorm']
])('a sky that is %s, by day: %s, is shown as %s', async (sky, isDay, icon, name) => {
	answers({ ...weather, sky, isDay });
	render(Dashboard);
	await serverShows();
	expect(text(outside())).toContain(`${icon} 7.1 °C ${name}`);
});

test('why the weather is not known is told, until it is', async () => {
	refuses('{"message":"Set where the home is to know its weather"}');
	render(Dashboard);
	await serverShows([], null);
	expect(screen.getByRole('status').textContent).toBe('Set where the home is to know its weather');
	expect(screen.queryByText('Loading the weather…')).toBeNull();

	answers(weather);
	await serverShows();
	expect(screen.queryByRole('status')).toBeNull();
	expect(text(outside())).toContain('7.1 °C');
});

test('a failure without a reason is still told', async () => {
	refuses('');
	render(Dashboard);
	await serverShows();
	expect(screen.getByRole('status').textContent).toBe('Loading the weather failed');
});

test('the weather is loaded again every 15 minutes while shown, and not with each update of the home', async () => {
	let answer!: (response: Response) => void;
	fetchMock.mockImplementation(() => new Promise((resolve) => (answer = resolve)));
	render(Dashboard);
	await serverShows();
	expect(screen.getByText('Loading the weather…')).toBeTruthy();
	answer(new Response(JSON.stringify(weather)));
	await settle();
	await serverShows();
	expect(fetchMock).toHaveBeenCalledTimes(1);

	answers({ ...weather, temperature: 8 });
	await vi.advanceTimersByTimeAsync(15 * 60_000 - 1);
	expect(fetchMock).toHaveBeenCalledTimes(1);
	await vi.advanceTimersByTimeAsync(1);
	await settle();
	expect(text(outside())).toContain('8 °C Cloudy');

	await fireEvent.click(screen.getByRole('link', { name: 'Home' }));
	await vi.advanceTimersByTimeAsync(60 * 60_000);
	expect(fetchMock).toHaveBeenCalledTimes(2);
});

test('the weather is loaded again when the home moves', async () => {
	answers(weather);
	render(Dashboard);
	await serverShows();
	await serverShows([], { ...paris, latitude: 45 });
	expect(fetchMock).toHaveBeenCalledTimes(2);
	await serverShows([], { ...paris, latitude: 45, longitude: 5 });
	expect(fetchMock).toHaveBeenCalledTimes(3);
});

test('the temperature and humidity inside are those the devices measure', async () => {
	answers(weather);
	const device = (name: string, levels?: object, room?: string) => ({ id: name, name, kind: 'climate', room, levels });
	render(Dashboard);
	await serverShows();
	expect(lines('Inside')).toEqual(['No device measures the temperature yet.']);

	await serverShows([
		device('Bedroom', { temperature: 19.5, humidity: 45 }, 'Upstairs'),
		device('Cellar', { humidity: 70 }),
		device('Heating', { temperature: null }),
		device('Hallway', { battery: 80 }),
		device('Hall button')
	]);
	expect(lines('Inside')).toEqual([
		'Bedroom · Upstairs 19.5 °C 45% humidity',
		'Cellar 70% humidity',
		'Heating not reported yet'
	]);
});
