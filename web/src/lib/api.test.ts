import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { followDevices, pressButton, renameDevice, sendCommand, type Light } from './api';
import { FakeSocket, fetchMock, installFakes, removeFakes } from './testing';

const kitchen: Light = {
	id: 'kitchen',
	name: 'Kitchen',
	kind: 'light',
	on: true,
	brightness: null,
	reportedAt: 1
};

beforeEach(installFakes);
afterEach(removeFakes);

describe('sending a command', () => {
	test('posts it as JSON to the device and returns the confirmed state', async () => {
		fetchMock.mockResolvedValue(new Response(JSON.stringify(kitchen)));

		const confirmed = await sendCommand('living room/1', { type: 'set_brightness', percent: 40 });

		expect(confirmed).toEqual(kitchen);

		expect(fetchMock).toHaveBeenCalledExactlyOnceWith('/api/devices/living%20room%2F1/commands', {
			method: 'POST',
			headers: { 'content-type': 'application/json' },
			body: '{"type":"set_brightness","percent":40}'
		});
	});

	test.each([
		['the reason given by the server', '{"message":"No answer"}', 'No answer'],
		['a general message if the reason is missing', '{}', 'The command failed'],
		['a general message if the reply is not JSON', '<html>', 'The command failed']
	])('fails with %s', async (_, body, message) => {
		fetchMock.mockResolvedValue(new Response(body, { status: 500 }));

		await expect(sendCommand('kitchen', { type: 'turn_on' })).rejects.toThrow(new Error(message));
	});

	test('says so when the server cannot be reached', async () => {
		fetchMock.mockRejectedValue(new TypeError('network'));

		await expect(sendCommand('kitchen', { type: 'turn_on' })).rejects.toThrow(
			new Error('The server cannot be reached')
		);
	});
});

describe('renaming a device', () => {
	test('puts the new name to the device and returns the renamed device', async () => {
		fetchMock.mockResolvedValue(new Response(JSON.stringify(kitchen)));

		const renamed = await renameDevice('living room/1', 'Pantry');

		expect(renamed).toEqual(kitchen);
		expect(fetchMock).toHaveBeenCalledExactlyOnceWith('/api/devices/living%20room%2F1/name', {
			method: 'PUT',
			headers: { 'content-type': 'application/json' },
			body: '{"name":"Pantry"}'
		});
	});

	test.each([
		['the reason given by the server', '{"message":"Too long"}', 'Too long'],
		['a general message if the reason is missing', '{}', 'The rename failed']
	])('fails with %s', async (_, body, message) => {
		fetchMock.mockResolvedValue(new Response(body, { status: 422 }));

		await expect(renameDevice('kitchen', 'Pantry')).rejects.toThrow(new Error(message));
	});

	test('says so when the server cannot be reached', async () => {
		fetchMock.mockRejectedValue(new TypeError('network'));

		await expect(renameDevice('kitchen', 'Pantry')).rejects.toThrow(
			new Error('The server cannot be reached')
		);
	});
});

describe('pressing a simulated button', () => {
	test('asks the simulator to press it', async () => {
		fetchMock.mockResolvedValue(new Response(null, { status: 204 }));

		await expect(pressButton('hall button/1', 'double')).resolves.toBeUndefined();

		expect(fetchMock).toHaveBeenCalledExactlyOnceWith('/api/simulator/hall%20button%2F1', {
			method: 'POST',
			headers: { 'content-type': 'application/json' },
			body: '{"type":"press","press":"double"}'
		});
	});

	test('fails with a general message, since the simulator gives no reason', async () => {
		fetchMock.mockResolvedValue(new Response(null, { status: 404 }));

		await expect(pressButton('attic', 'short')).rejects.toThrow(new Error('The press failed'));
	});

	test('says so when the server cannot be reached', async () => {
		fetchMock.mockRejectedValue(new TypeError('network'));

		await expect(pressButton('hall-button', 'long')).rejects.toThrow(
			new Error('The server cannot be reached')
		);
	});
});

describe('following devices', () => {
	function follow() {
		const onDevices = vi.fn();
		const onConnected = vi.fn();
		return { onDevices, onConnected, stop: followDevices(onDevices, onConnected) };
	}

	test.each([
		['http:', 'ws://home.local:8080/api/live'],
		['https:', 'wss://home.local:8080/api/live']
	])('connects to the server of an %s page', (protocol, url) => {
		vi.stubGlobal('location', { protocol, host: 'home.local:8080' });

		follow();

		expect(FakeSocket.latest.url).toBe(url);
	});

	test('passes on each update', () => {
		const { onDevices, onConnected } = follow();

		FakeSocket.latest.onmessage!({ data: JSON.stringify([kitchen]) });

		expect(onConnected).toHaveBeenCalledExactlyOnceWith(true, '');
		expect(onDevices).toHaveBeenCalledExactlyOnceWith([kitchen]);
	});

	test('reconnects one second after losing the connection', () => {
		const { onConnected } = follow();

		FakeSocket.latest.onclose!({ reason: '' });

		expect(onConnected).toHaveBeenCalledExactlyOnceWith(false, '');
		vi.advanceTimersByTime(999);
		expect(FakeSocket.all).toHaveLength(1);
		vi.advanceTimersByTime(1);
		expect(FakeSocket.all).toHaveLength(2);
	});

	test('passes on why the server closed the connection', () => {
		const { onConnected } = follow();

		FakeSocket.latest.onclose!({ reason: 'Storage failed: disk is full' });

		expect(onConnected).toHaveBeenCalledExactlyOnceWith(false, 'Storage failed: disk is full');
	});

	test('stopping closes the connection for good', () => {
		const { onConnected, stop } = follow();
		const close = vi.spyOn(FakeSocket.latest, 'close');

		stop();

		expect(close).toHaveBeenCalledOnce();
		vi.advanceTimersByTime(5000);
		expect(onConnected).not.toHaveBeenCalled();
		expect(FakeSocket.all).toHaveLength(1);
	});

	test('stopping cancels a planned reconnection', () => {
		const { stop } = follow();
		FakeSocket.latest.onclose!({ reason: '' });

		stop();

		vi.advanceTimersByTime(5000);
		expect(FakeSocket.all).toHaveLength(1);
	});
});
