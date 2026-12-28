import type { DayForecast, HourForecast, Sky } from './api';

const SKIES: Record<Sky, { icon: string; name: string }> = {
	clear: { icon: '☀️', name: 'Clear sky' },
	partly_cloudy: { icon: '⛅', name: 'Partly cloudy' },
	cloudy: { icon: '☁️', name: 'Cloudy' },
	fog: { icon: '🌫️', name: 'Fog' },
	rain: { icon: '🌧️', name: 'Rain' },
	snow: { icon: '🌨️', name: 'Snow' },
	storm: { icon: '⛈️', name: 'Thunderstorm' }
};

export function skyName(sky: Sky) {
	return SKIES[sky].name;
}

export function skyIcon(sky: Sky, isDay = true) {
	return sky === 'clear' && !isDay ? '🌙' : SKIES[sky].icon;
}

export function degrees(temperature: number) {
	return `${Math.round(temperature)}°`;
}

/** Such as "Mon 28". A date alone is midnight in UTC, whatever the time zone of the browser. */
export function shortDay(date: string) {
	const day = new Date(date);
	return `${day.toLocaleDateString('en', { weekday: 'short', timeZone: 'UTC' })} ${day.getUTCDate()}`;
}

/** The hours that are not over yet, the one it is included. */
export function hoursLeft(hours: HourForecast[], time: string) {
	return hours.filter(({ at }) => parseInt(at) >= parseInt(time));
}

export type Scale = { ticks: number[]; percent: (temperature: number) => number };

/** Round temperatures around all of these, and how high each temperature is between them. */
export function scaleOf(temperatures: number[]): Scale {
	const lowest = Math.min(...temperatures);
	const highest = Math.max(...temperatures);
	const step = highest - lowest > 12 ? 5 : 2;
	const bottom = Math.floor(lowest / step);
	const top = Math.max(Math.ceil(highest / step), bottom + 1);
	const ticks = Array.from({ length: top - bottom + 1 }, (_, index) => (bottom + index) * step);
	return { ticks, percent: (temperature) => ((temperature / step - bottom) / (top - bottom)) * 100 };
}

export type Point = HourForecast & { date: string; x: number };

/** Every hour of the week, with how far along the week it is, in percent. */
export function pointsOf(days: DayForecast[]): Point[] {
	const hours = days.flatMap(({ date, hours }) => hours.map((hour) => ({ ...hour, date })));
	return hours.map((hour, index) => ({ ...hour, x: (index / hours.length) * 100 }));
}

/** The point of the hour it is, today. */
export function pointAt(points: Point[], time: string) {
	return points.find(({ at }) => at.slice(0, 2) === time.slice(0, 2));
}

/** The point nearest to where the pointer is, from 0 on the left of the chart to 1 on its right. */
export function nearest(points: Point[], along: number) {
	const index = Math.round(along * points.length);
	return points[Math.min(Math.max(index, 0), points.length - 1)];
}
