import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import {
	addAutomation,
	changeAutomation,
	choosePassword,
	followHome,
	loadAccess,
	logIn,
	logOut,
	logOutEverywhere,
	loadHistory,
	pressButton,
	removeAutomation,
	setPlace,
	renameDevice,
	sendCommand,
	type Automation,
	type Light
} from './api';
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

describe('loading the history', () => {
	test('asks for a page of the home or of one device, before an entry', async () => {
		const entries = [
			{ id: 3, device: 'kitchen', at: 5, change: { type: 'press', press: 'long' }, cause: { type: 'device' } }
		];
		fetchMock.mockImplementation(async () => new Response(JSON.stringify({ entries })));

		expect(await loadHistory()).toEqual(entries);
		expect(fetchMock).toHaveBeenLastCalledWith('/api/history', { method: 'GET' });
		await loadHistory('living room/1');
		expect(fetchMock).toHaveBeenLastCalledWith('/api/history?device=living+room%2F1', { method: 'GET' });
		await loadHistory(undefined, 12);
		expect(fetchMock).toHaveBeenLastCalledWith('/api/history?before=12', { method: 'GET' });
		await loadHistory('kitchen', 0);
		expect(fetchMock).toHaveBeenLastCalledWith('/api/history?device=kitchen&before=0', { method: 'GET' });
	});

	test('fails with the reason given by the server, or says loading failed', async () => {
		fetchMock.mockResolvedValueOnce(new Response('{"message":"Unknown device cellar"}', { status: 404 }));
		await expect(loadHistory('cellar')).rejects.toThrow(new Error('Unknown device cellar'));

		fetchMock.mockResolvedValueOnce(new Response('<html>', { status: 500 }));
		await expect(loadHistory()).rejects.toThrow(new Error('Loading the history failed'));
	});
});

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
			new Error('The home cannot be reached')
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
			new Error('The home cannot be reached')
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

		await pressButton('hall-switch', 'long', 'Off');
		expect(fetchMock.mock.lastCall![1]!.body).toBe('{"type":"press","press":"long","button":"Off"}');
	});

	test('fails with a general message, since the simulator gives no reason', async () => {
		fetchMock.mockResolvedValue(new Response(null, { status: 404 }));

		await expect(pressButton('attic', 'short')).rejects.toThrow(new Error('The press failed'));
	});

	test('says so when the server cannot be reached', async () => {
		fetchMock.mockRejectedValue(new TypeError('network'));

		await expect(pressButton('hall-button', 'long')).rejects.toThrow(
			new Error('The home cannot be reached')
		);
	});
});

describe('managing automations', () => {
	const automation: Automation = {
		name: 'Night light',
		triggers: [{ type: 'press', device: 'hall-button', press: 'double' }],
		action: { devices: ['kitchen'], command: { type: 'turn_on' } },
		conditions: []
	};
	const saved = { id: 3, ...automation };
	const json = {
		method: 'POST',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify(automation)
	};

	test('adding posts it and returns it with its id', async () => {
		fetchMock.mockResolvedValue(new Response(JSON.stringify(saved), { status: 201 }));

		await expect(addAutomation(automation)).resolves.toEqual(saved);

		expect(fetchMock).toHaveBeenCalledExactlyOnceWith('/api/automations', json);
	});

	test('changing puts it at its id', async () => {
		fetchMock.mockResolvedValue(new Response(JSON.stringify(saved)));

		await expect(changeAutomation(3, automation)).resolves.toEqual(saved);

		expect(fetchMock).toHaveBeenCalledExactlyOnceWith('/api/automations/3', { ...json, method: 'PUT' });
	});

	test('removing deletes it', async () => {
		fetchMock.mockResolvedValue(new Response(null, { status: 204 }));

		await expect(removeAutomation(3)).resolves.toBeUndefined();

		expect(fetchMock).toHaveBeenCalledExactlyOnceWith('/api/automations/3', {
			method: 'DELETE',
			headers: { 'content-type': 'application/json' },
			body: '{}'
		});
	});

	test.each([
		['adding', () => addAutomation(automation), 'Saving the automation failed'],
		['changing', () => changeAutomation(3, automation), 'Saving the automation failed'],
		['removing', () => removeAutomation(3), 'Deleting the automation failed']
	])('%s fails with the reason given by the server, or a general message', async (_, act, general) => {
		fetchMock.mockResolvedValueOnce(new Response('{"message":"Kitchen is not a button"}', { status: 422 }));
		await expect(act()).rejects.toThrow(new Error('Kitchen is not a button'));

		fetchMock.mockResolvedValueOnce(new Response(null, { status: 500 }));
		await expect(act()).rejects.toThrow(new Error(general));
	});
});

describe('following the home', () => {
	const stops: (() => void)[] = [];
	afterEach(() => stops.splice(0).forEach((stop) => stop()));

	function follow() {
		const onHome = vi.fn();
		const onConnected = vi.fn();
		const stop = followHome(onHome, onConnected);
		stops.push(stop);
		return { onHome, onConnected, stop };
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
		const { onHome, onConnected } = follow();
		const home = { devices: [kitchen], automations: [] };

		FakeSocket.latest.onmessage!({ data: JSON.stringify(home) });

		expect(onConnected).toHaveBeenCalledExactlyOnceWith(true, '');
		expect(onHome).toHaveBeenCalledExactlyOnceWith(home);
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

	test('gives up on a connection that shows nothing after five seconds', () => {
		const { onConnected } = follow();
		vi.advanceTimersByTime(4999);
		expect(onConnected).not.toHaveBeenCalled();
		vi.advanceTimersByTime(1);
		expect(onConnected).toHaveBeenCalledExactlyOnceWith(false, '');
		vi.advanceTimersByTime(1000);
		expect(FakeSocket.all).toHaveLength(2);

		FakeSocket.latest.onmessage!({ data: '{}' });
		vi.advanceTimersByTime(60_000);
		expect(FakeSocket.all).toHaveLength(2);
		expect(onConnected).toHaveBeenLastCalledWith(true, '');
	});

	test('a new connection has five seconds of its own', () => {
		const { onConnected } = follow();
		vi.advanceTimersByTime(4000);
		window.dispatchEvent(new Event('online'));
		vi.advanceTimersByTime(4999);
		expect(onConnected).not.toHaveBeenCalled();
		vi.advanceTimersByTime(1);
		expect(onConnected).toHaveBeenCalledOnce();
	});

	test('a connection lost at once is not given up on again', () => {
		const { onConnected } = follow();
		vi.advanceTimersByTime(4500);
		FakeSocket.latest.onclose!({ reason: '' });
		vi.advanceTimersByTime(600);
		expect(onConnected).toHaveBeenCalledOnce();
	});

	test.each([
		['the phone wakes up', () => document.dispatchEvent(new Event('visibilitychange'))],
		['the network is back', () => window.dispatchEvent(new Event('online'))]
	])('connects again when %s, since the connection may be dead', (_, happens) => {
		const { onConnected, stop } = follow();
		const first = FakeSocket.latest;
		first.onmessage!({ data: '{}' });
		const close = vi.spyOn(first, 'close');
		const hidden = vi.spyOn(document, 'hidden', 'get').mockReturnValue(true);
		happens();
		expect(FakeSocket.all).toHaveLength(1);

		hidden.mockReturnValue(false);
		happens();
		expect(close).toHaveBeenCalledOnce();
		expect(FakeSocket.all).toHaveLength(2);
		expect(onConnected).toHaveBeenCalledExactlyOnceWith(true, '');

		FakeSocket.latest.onclose!({ reason: '' });
		happens();
		expect(FakeSocket.all).toHaveLength(3);
		vi.advanceTimersByTime(1000);
		expect(FakeSocket.all).toHaveLength(3);

		stop();
		happens();
		vi.advanceTimersByTime(60_000);
		expect(FakeSocket.all).toHaveLength(3);
		hidden.mockRestore();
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

describe('the place of the home', () => {
	const paris = { latitude: 48.8566, longitude: 2.3522, timeZone: 'Europe/Paris' };

	test('setting puts it and returns it', async () => {
		fetchMock.mockResolvedValue(new Response(JSON.stringify(paris)));

		await expect(setPlace(paris)).resolves.toEqual(paris);

		expect(fetchMock).toHaveBeenCalledExactlyOnceWith('/api/place', {
			method: 'PUT',
			headers: { 'content-type': 'application/json' },
			body: JSON.stringify(paris)
		});
	});

	test('setting fails with the reason given by the server, or a general message', async () => {
		fetchMock.mockResolvedValueOnce(new Response('{"message":"Unknown time zone Mars"}', { status: 422 }));
		await expect(setPlace(paris)).rejects.toThrow(new Error('Unknown time zone Mars'));

		fetchMock.mockResolvedValueOnce(new Response(null, { status: 500 }));
		await expect(setPlace(paris)).rejects.toThrow(new Error('Saving the location failed'));
	});
});

describe('the household password', () => {
	const json = { method: 'POST', headers: { 'content-type': 'application/json' } };

	test('asks whether a password is chosen and this device logged in', async () => {
		fetchMock.mockResolvedValue(new Response('{"password":true,"loggedIn":false}'));

		await expect(loadAccess()).resolves.toEqual({ password: true, loggedIn: false });

		expect(fetchMock).toHaveBeenCalledExactlyOnceWith('/api/access', {
			method: 'GET',
			signal: expect.any(AbortSignal)
		});
	});

	test('sends the password to choose it, to log in, and nothing to log out', async () => {
		fetchMock.mockImplementation(async () => new Response(null, { status: 204 }));

		await expect(choosePassword('correct horse battery')).resolves.toBeUndefined();
		await expect(logIn('correct horse battery')).resolves.toBeUndefined();
		await expect(logOut()).resolves.toBeUndefined();
		await expect(logOutEverywhere()).resolves.toBeUndefined();

		const password = '{"password":"correct horse battery"}';
		expect(fetchMock.mock.calls).toEqual([
			['/api/access/setup', { ...json, body: password }],
			['/api/access/login', { ...json, body: password }],
			['/api/access/logout', { ...json, body: '{}' }],
			['/api/access/logout-everywhere', { ...json, body: '{}' }]
		]);
	});

	test('fails with a general message when the server gives no reason', async () => {
		fetchMock.mockImplementation(async () => new Response(null, { status: 500 }));

		await expect(loadAccess()).rejects.toThrow(new Error('The home cannot be reached'));
		await expect(choosePassword('x')).rejects.toThrow(new Error('Choosing the password failed'));
		await expect(logIn('x')).rejects.toThrow(new Error('Logging in failed'));
		await expect(logOut()).rejects.toThrow(new Error('Logging out failed'));
		await expect(logOutEverywhere()).rejects.toThrow(new Error('Logging out failed'));
	});
});
