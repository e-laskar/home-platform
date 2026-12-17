import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { followDevices, sendCommand, type Device } from './api';
import { FakeSocket, fetchMock, installFakes, removeFakes } from './testing';

beforeEach(installFakes);
afterEach(removeFakes);

describe('sending a command', () => {
	test('posts it as JSON to the device', async () => {
		fetchMock.mockResolvedValue(new Response('{}'));

		await sendCommand('living room/1', 'turn_off');

		expect(fetchMock).toHaveBeenCalledExactlyOnceWith('/api/devices/living%20room%2F1/commands', {
			method: 'POST',
			headers: { 'content-type': 'application/json' },
			body: '{"type":"turn_off"}'
		});
	});

	test.each([
		['the reason given by the server', '{"message":"No answer"}', 'No answer'],
		['a general message if the reason is missing', '{}', 'The command failed'],
		['a general message if the reply is not JSON', '<html>', 'The command failed']
	])('fails with %s', async (_, body, message) => {
		fetchMock.mockResolvedValue(new Response(body, { status: 500 }));

		await expect(sendCommand('kitchen', 'turn_on')).rejects.toThrow(new Error(message));
	});

	test('says so when the server cannot be reached', async () => {
		fetchMock.mockRejectedValue(new TypeError('network'));

		await expect(sendCommand('kitchen', 'turn_on')).rejects.toThrow(
			new Error('The server cannot be reached')
		);
	});
});

describe('following devices', () => {
	const kitchen: Device = { id: 'kitchen', name: 'Kitchen', on: true, reportedAt: 1 };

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

		expect(onConnected).toHaveBeenCalledExactlyOnceWith(true);
		expect(onDevices).toHaveBeenCalledExactlyOnceWith([kitchen]);
	});

	test('reconnects one second after losing the connection', () => {
		const { onConnected } = follow();

		FakeSocket.latest.onclose!();

		expect(onConnected).toHaveBeenCalledExactlyOnceWith(false);
		vi.advanceTimersByTime(999);
		expect(FakeSocket.all).toHaveLength(1);
		vi.advanceTimersByTime(1);
		expect(FakeSocket.all).toHaveLength(2);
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
		FakeSocket.latest.onclose!();

		stop();

		vi.advanceTimersByTime(5000);
		expect(FakeSocket.all).toHaveLength(1);
	});
});
