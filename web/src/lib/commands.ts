import type { Command, Device, Light, White } from './api';

export type CommandType = Command['type'];

export const TAKES: Record<CommandType, Device['kind'][]> = {
	turn_on: ['light', 'plug'],
	turn_off: ['light', 'plug'],
	set_brightness: ['light'],
	brighten: ['light'],
	dim: ['light'],
	open: ['cover'],
	close: ['cover'],
	stop: ['cover'],
	set_position: ['cover'],
	set_target: ['thermostat'],
	set_color_temperature: ['light']
};

export const COMMANDS: Record<CommandType, string> = {
	turn_on: 'Turn on',
	turn_off: 'Turn off',
	set_brightness: 'Set the brightness',
	brighten: 'Brighten',
	dim: 'Dim',
	open: 'Open',
	close: 'Close',
	stop: 'Stop',
	set_position: 'Move to a position',
	set_target: 'Set the temperature',
	set_color_temperature: 'Set the color temperature'
};

/** What a percentage is, for the commands that take one. */
export const PERCENTS: Partial<Record<CommandType, { label: string; min: number; first: number }>> = {
	set_brightness: { label: 'Brightness', min: 1, first: 100 },
	brighten: { label: 'Step in %', min: 1, first: 20 },
	dim: { label: 'Step in %', min: 1, first: 20 },
	set_position: { label: 'Position', min: 0, first: 100 }
};

/** The color temperature a new setting starts from: the warm white of a bulb at home. */
export const WARM_WHITE = 2700;

export const COMMAND_TYPES = Object.keys(COMMANDS) as CommandType[];

/** The commands of a device that always do the same: a step depends on the brightness it starts from. */
export function commandsOf(device: Device): CommandType[] {
	return COMMAND_TYPES.filter((type) => {
		if (type === 'brighten' || type === 'dim') return false;
		if (type === 'set_brightness') return device.kind === 'light' && device.brightness !== null;
		if (type === 'set_position') return device.kind === 'cover' && device.position !== null;
		if (type === 'set_color_temperature') return hasWhiteTones(device);
		return TAKES[type].includes(device.kind);
	});
}

/** The white of a light with white tones, and null for any other device. */
export function whiteOf(device: Device | Light): White | null {
	return (device as Light).white ?? null;
}

export function hasWhiteTones(device: Device) {
	return whiteOf(device) !== null;
}

export function commandOf(type: CommandType, percent: number, target: number, kelvin: number): Command {
	if (type === 'set_brightness' || type === 'set_position') return { type, percent };
	if (type === 'brighten' || type === 'dim') return { type, percent };
	if (type === 'set_target') return { type, target };
	if (type === 'set_color_temperature') return { type, kelvin };
	return { type };
}

export function ordered(command: Command, chosen: string) {
	if (command.type === 'set_brightness') return `set ${chosen} to ${command.percent}%`;
	if (command.type === 'brighten' || command.type === 'dim') return `${command.type} ${chosen} by ${command.percent}%`;
	if (command.type === 'set_position') return `move ${chosen} to ${command.percent}%`;
	if (command.type === 'set_target') return `set ${chosen} to ${command.target} °C`;
	if (command.type === 'set_color_temperature') {
		const percent = command.percent === undefined ? '' : `${command.percent}% at `;
		return `set ${chosen} to ${percent}${command.kelvin} K`;
	}
	return `${COMMANDS[command.type].toLowerCase()} ${chosen}`;
}
