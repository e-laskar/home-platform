import type { Device, Measure } from './api';

export const MEASURES: Measure[] = ['temperature', 'humidity', 'battery'];

export function measuredBy(device: Device): Measure[] {
	return MEASURES.filter((measure) => device.levels?.[measure] !== undefined);
}

export function withUnit(measure: Measure, value: number) {
	return measure === 'temperature' ? `${value} °C` : `${value}%`;
}

export function capitalized(text: string) {
	return text[0].toUpperCase() + text.slice(1);
}
