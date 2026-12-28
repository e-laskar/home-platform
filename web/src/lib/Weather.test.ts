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

const hour = (at: string, temperature: number, more: object = {}) => ({
	...{ at, temperature, sky: 'rain' as Sky, isDay: true, rainChance: 80, rain: 1.2, wind: 14.6 },
	...more
});
const weather = {
	at: '12:15',
	temperature: 7.1,
	feelsLike: 2.9,
	humidity: 79,
	wind: 18.7,
	gusts: 41.8,
	sky: 'cloudy' as Sky,
	isDay: true,
	days: [
		{
			...{ date: '2026-12-28', sky: 'rain', lowest: 4, highest: 9, rainChance: 60, rain: 3.3 },
			...{ wind: 21.9, gusts: 45.4, uv: 0.7, sunrise: '08:17', sunset: '15:58' },
			hours: [hour('00:00', 4), hour('12:00', 9)]
		},
		{
			...{ date: '2026-12-29', sky: 'snow', lowest: 0, highest: 5, rainChance: null, rain: 0 },
			...{ wind: 9.6, gusts: 20.2, uv: null, sunrise: '08:18', sunset: '15:59' },
			hours: [hour('00:00', 0, { sky: 'clear', isDay: false, rainChance: null, rain: 0 }), hour('12:00', 5)]
		}
	]
};
const paris = { latitude: 48.8566, longitude: 2.3522, timeZone: 'Europe/Paris' };
const answers = (told: object) => fetchMock.mockImplementation(async () => new Response(JSON.stringify(told)));
const refuses = (body: string) => fetchMock.mockImplementation(async () => new Response(body, { status: 502 }));

async function settle() {
	for (let i = 0; i < 10; i++) await tick();
}

async function serverShows(place: object | null = paris) {
	FakeSocket.latest.onmessage!({ data: JSON.stringify({ devices: [], automations: [], scenes: [], place }) });
	await settle();
}

const text = (element: Element) => element.textContent!.replace(/\s+/g, ' ').trim();
const region = (name: string) => screen.getByRole('region', { name });
const outside = () => region('Outside now');
const days = () => [...region('The week ahead').querySelectorAll('details')];

test('the weather page is opened from the navigation, and left', async () => {
	window.location.hash = '';
	answers(weather);
	render(Dashboard);
	await serverShows();
	const link = (name: string) => screen.getByRole('link', { name });
	expect(link('Weather').getAttribute('aria-current')).toBeNull();
	expect(screen.queryByRole('region', { name: 'Outside now' })).toBeNull();
	expect(fetchMock).not.toHaveBeenCalled();

	expect(await fireEvent.click(link('Weather'))).toBe(false);
	expect(window.location.hash).toBe('#weather');
	expect(link('Weather').getAttribute('aria-current')).toBe('page');
	expect(link('Home').getAttribute('aria-current')).toBeNull();
	await settle();
	expect(outside()).toBeTruthy();

	await fireEvent.click(link('Home'));
	expect(window.location.hash).toBe('');
	expect(screen.queryByRole('region', { name: 'Outside now' })).toBeNull();
});

test('the weather outside is told', async () => {
	answers(weather);
	render(Dashboard);
	await serverShows();

	expect(fetchMock.mock.lastCall![0]).toBe('/api/weather');
	expect(fetchMock.mock.lastCall![1]!.method).toBe('GET');
	const told = text(outside());
	expect(told).toContain('☁️ 7.1 °C Cloudy');
	for (const fact of ['Feels like2.9 °C', 'Humidity79%', 'Wind19 km/h', 'Gusts42 km/h']) expect(told).toContain(fact);
	expect(screen.getByRole('link', { name: 'Open-Meteo.com' })).toBeTruthy();
	expect(screen.queryByRole('status')).toBeNull();
	expect(screen.queryByText('Loading the weather…')).toBeNull();
});

test('a clear night shows the moon', async () => {
	answers({ ...weather, sky: 'clear', isDay: false });
	render(Dashboard);
	await serverShows();
	expect(text(outside())).toContain('🌙 7.1 °C Clear sky');
});

test('each day of the week is told, today first and open', async () => {
	answers(weather);
	render(Dashboard);
	await serverShows();

	expect(days().map((day) => text(day.querySelector('summary')!))).toEqual([
		'Today 🌧️ Rain 💧 60% 4° 9°',
		'Tue 29 🌨️ Snow 0° 5°'
	]);
	expect(days().map((day) => day.open)).toEqual([true, false]);
	const facts = (day: Element) => [...day.querySelectorAll('dl > div')].map(text);
	expect(days().map(facts)).toEqual([
		['Rain3.3 mm', 'Windup to 22 km/h', 'Gustsup to 45 km/h', 'UV index1', 'Sunrise08:17', 'Sunset15:58'],
		['Rain0 mm', 'Windup to 10 km/h', 'Gustsup to 20 km/h', 'Sunrise08:18', 'Sunset15:59']
	]);
	const bars = days().map((day) => day.querySelector<HTMLElement>('.range span')!.style);
	expect(bars.map(({ left, right }) => [left, right])).toEqual([
		['40%', '10%'],
		['0%', '50%']
	]);
});

test('each day is told hour by hour, without the hours of today that are over', async () => {
	answers(weather);
	render(Dashboard);
	await serverShows();
	const hours = (day: Element) => [...day.querySelectorAll('li')].map(text);
	expect(days().map(hours)).toEqual([
		['12:00 🌧️ 9° 💧 80% 1.2 mm 15 km/h'],
		['00:00 🌙 0° 0 mm 15 km/h', '12:00 🌧️ 5° 💧 80% 1.2 mm 15 km/h']
	]);
	const tuesday = within(days()[1]).getByRole('region', { name: 'Tue 29, hour by hour', hidden: true });
	const skies = within(tuesday).getAllByRole('img', { hidden: true });
	expect(skies.map((sky) => sky.getAttribute('aria-label'))).toEqual(['Clear sky', 'Rain']);
});

test('the temperature of the week is drawn, and told where the pointer is', async () => {
	answers(weather);
	render(Dashboard);
	await serverShows();
	const chart = region('Temperature this week');
	const plot = screen.getByRole('img', { name: 'Temperature this week, hour by hour, in °C' });
	const styles = (selector: string) =>
		[...chart.querySelectorAll<HTMLElement>(selector)].map(({ style }) => [style.left, style.bottom]);

	expect(chart.querySelector('polyline')!.getAttribute('points')).toBe('0,60 25,10 50,100 75,50');
	expect([...chart.querySelectorAll('.scale span')].map(text)).toEqual(['0°', '2°', '4°', '6°', '8°', '10°']);
	expect(styles('.scale span').map(([, bottom]) => bottom)).toEqual(['0%', '20%', '40%', '60%', '80%', '100%']);
	expect(styles('.grid').map(([, bottom]) => bottom)).toEqual(['0%', '20%', '40%', '60%', '80%', '100%']);
	expect(styles('.midnight')).toEqual([
		['0%', ''],
		['50%', '']
	]);
	expect([...chart.querySelectorAll('.days span')].map(text)).toEqual(['Mon 28', 'Tue 29']);
	expect(text(chart.querySelector('.now')!)).toBe('Now 7°');
	expect(styles('.dot')).toEqual([['25%', '71%']]);
	expect(styles('.now')).toEqual([['25%', '71%']]);

	vi.spyOn(plot, 'getBoundingClientRect').mockReturnValue({ left: 100, width: 200 } as DOMRect);
	const pointAt = async (type: string, clientX: number) => {
		plot.dispatchEvent(new MouseEvent(type, { clientX, bubbles: true }));
		await tick();
	};
	await pointAt('pointermove', 205);
	expect(text(screen.getByRole('status'))).toBe('0 °C Tue 29, 00:00 🌙');
	expect(screen.getByRole('status').classList.contains('before')).toBe(false);
	expect(styles('.dot')).toEqual([['50%', '0%']]);
	expect(chart.querySelector('.now')).toBeNull();
	await pointAt('pointerdown', 250);
	expect(text(screen.getByRole('status'))).toBe('5 °C Tue 29, 12:00 🌧️');
	expect(screen.getByRole('status').classList.contains('before')).toBe(true);

	await fireEvent.pointerLeave(plot);
	expect(screen.queryByRole('status')).toBeNull();
	expect(chart.querySelector('.now')).toBeTruthy();
});

test('why the weather is not known is told, until it is', async () => {
	refuses('{"message":"Set where the home is to know its weather"}');
	render(Dashboard);
	await serverShows(null);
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
	await serverShows({ ...paris, latitude: 45 });
	expect(fetchMock).toHaveBeenCalledTimes(2);
	await serverShows({ ...paris, latitude: 45, longitude: 5 });
	expect(fetchMock).toHaveBeenCalledTimes(3);
});
