import { expect, test } from 'vitest';
import type { DayForecast, Sky } from './api';
import { degrees, hoursLeft, nearest, pointAt, pointsOf, scaleOf, shortDay, skyIcon, skyName } from './forecast';

test.each<[Sky, string, string]>([
	['clear', '☀️', 'Clear sky'],
	['partly_cloudy', '⛅', 'Partly cloudy'],
	['cloudy', '☁️', 'Cloudy'],
	['fog', '🌫️', 'Fog'],
	['rain', '🌧️', 'Rain'],
	['snow', '🌨️', 'Snow'],
	['storm', '⛈️', 'Thunderstorm']
])('a sky that is %s is shown as %s %s', (sky, icon, name) => {
	expect([skyIcon(sky), skyName(sky)]).toEqual([icon, name]);
});

test('a clear sky at night has the moon, and only a clear one', () => {
	expect(skyIcon('clear', false)).toBe('🌙');
	expect(skyIcon('clear', true)).toBe('☀️');
	expect(skyIcon('rain', false)).toBe('🌧️');
});

test('degrees are rounded, without a negative zero', () => {
	expect([degrees(9.6), degrees(-6.4), degrees(-0.3)]).toEqual(['10°', '-6°', '0°']);
});

test('a day is told by its weekday and number', () => {
	expect(shortDay('2026-12-28')).toBe('Mon 28');
	expect(shortDay('2027-01-03')).toBe('Sun 3');
});

test('the scale goes between round temperatures around them all', () => {
	const mild = scaleOf([4.3, 9.3, 7]);
	expect(mild.ticks).toEqual([4, 6, 8, 10]);
	expect([4, 7, 10].map(mild.percent)).toEqual([0, 50, 100]);
	expect(scaleOf([0, 12]).ticks).toEqual([0, 2, 4, 6, 8, 10, 12]);

	const wide = scaleOf([-6.4, 7.7]);
	expect(wide.ticks).toEqual([-10, -5, 0, 5, 10]);
	expect([-10, 0, 10].map(wide.percent)).toEqual([0, 50, 100]);

	expect(scaleOf([4, 4]).ticks).toEqual([4, 6]);
});

const hour = (at: string) => ({ at, temperature: 1, sky: 'rain', isDay: true, rainChance: 0, rain: 0, wind: 0 });
const days = [
	{ date: '2026-12-28', hours: [hour('00:00'), hour('13:00')] },
	{ date: '2026-12-29', hours: [hour('00:00'), hour('13:00')] }
] as DayForecast[];

test('the hours of all days follow each other along the week', () => {
	const points = pointsOf(days);
	expect(points.map(({ date, at, x }) => [date, at, x])).toEqual([
		['2026-12-28', '00:00', 0],
		['2026-12-28', '13:00', 25],
		['2026-12-29', '00:00', 50],
		['2026-12-29', '13:00', 75]
	]);
	expect(pointAt(points, '13:45')).toBe(points[1]);
	expect(pointAt(points, '14:00')).toBeUndefined();
});

test('the hours left start with the one it is', () => {
	const hours = pointsOf(days).slice(0, 2);
	expect(hoursLeft(hours, '00:30')).toEqual(hours);
	expect(hoursLeft(hours, '13:45')).toEqual([hours[1]]);
	expect(hoursLeft(hours, '14:00')).toEqual([]);
});

test('the pointer finds the nearest hour, even past the ends', () => {
	const points = pointsOf(days);
	const found = [-0.5, 0.1, 0.2, 0.5, 1, 2].map((along) => points.indexOf(nearest(points, along)));
	expect(found).toEqual([0, 0, 1, 2, 3, 3]);
});
