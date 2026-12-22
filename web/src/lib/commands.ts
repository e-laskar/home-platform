import type { Command, Device } from './api';

export type CommandType = Command['type'];

export const TAKES: Record<CommandType, Device['kind'][]> = {
	turn_on: ['light', 'plug'],
	turn_off: ['light', 'plug'],
	set_brightness: ['light'],
	open: ['cover'],
	close: ['cover'],
	stop: ['cover'],
	set_position: ['cover'],
	set_target: ['thermostat']
};

export const COMMANDS: Record<CommandType, string> = {
	turn_on: 'Turn on',
	turn_off: 'Turn off',
	set_brightness: 'Set the brightness',
	open: 'Open',
	close: 'Close',
	stop: 'Stop',
	set_position: 'Move to a position',
	set_target: 'Set the temperature'
};

export const COMMAND_TYPES = Object.keys(COMMANDS) as CommandType[];

export function commandsOf(device: Device): CommandType[] {
	return COMMAND_TYPES.filter((type) => {
		if (type === 'set_brightness') return device.kind === 'light' && device.brightness !== null;
		if (type === 'set_position') return device.kind === 'cover' && device.position !== null;
		return TAKES[type].includes(device.kind);
	});
}

export function commandOf(type: CommandType, percent: number, target: number): Command {
	if (type === 'set_brightness' || type === 'set_position') return { type, percent };
	if (type === 'set_target') return { type, target };
	return { type };
}

export function ordered(command: Command, chosen: string) {
	if (command.type === 'set_brightness') return `set ${chosen} to ${command.percent}%`;
	if (command.type === 'set_position') return `move ${chosen} to ${command.percent}%`;
	if (command.type === 'set_target') return `set ${chosen} to ${command.target} °C`;
	return `${COMMANDS[command.type].toLowerCase()} ${chosen}`;
}
