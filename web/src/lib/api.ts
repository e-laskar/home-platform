/** Mirrors `DeviceDto` in crates/adapters/http. */
export type Device = {
	id: string;
	name: string;
	on: boolean;
	/** Percentage, or null if the light cannot be dimmed. */
	brightness: number | null;
	/** Milliseconds since the Unix epoch. */
	reportedAt: number;
};

export type Command =
	| { type: 'turn_on' }
	| { type: 'turn_off' }
	| { type: 'set_brightness'; percent: number };

const RETRY_MS = 1000;

/** Returns the state the device confirmed. Throws an Error with a readable message if it failed. */
export function sendCommand(id: string, command: Command): Promise<Device> {
	return send('POST', `/api/devices/${encodeURIComponent(id)}/commands`, command, 'The command failed');
}

/** Returns the renamed device. Throws an Error with a readable message if it failed. */
export function renameDevice(id: string, name: string): Promise<Device> {
	return send('PUT', `/api/devices/${encodeURIComponent(id)}/name`, { name }, 'The rename failed');
}

async function send(method: string, path: string, body: object, failed: string): Promise<Device> {
	let response: Response;
	try {
		response = await fetch(path, {
			method,
			headers: { 'content-type': 'application/json' },
			body: JSON.stringify(body)
		});
	} catch {
		throw new Error('The server cannot be reached');
	}
	if (!response.ok) {
		// Stryker disable next-line ArrowFunction: `?.` below treats null and undefined alike.
		const reply = await response.json().catch(() => null);
		throw new Error(reply?.message ?? failed);
	}
	return response.json();
}

/**
 * Follows the live feed and reconnects when it drops. Every message holds all
 * devices, so nothing is missed across a reconnection. Returns a stop function.
 */
export function followDevices(
	onDevices: (devices: Device[]) => void,
	onConnected: (connected: boolean, reason: string) => void
): () => void {
	let socket: WebSocket;
	let retry: ReturnType<typeof setTimeout> | undefined;
	let stopped = false;

	function connect() {
		const scheme = location.protocol === 'https:' ? 'wss' : 'ws';
		socket = new WebSocket(`${scheme}://${location.host}/api/live`);
		socket.onmessage = (message) => {
			onConnected(true, '');
			onDevices(JSON.parse(message.data));
		};
		socket.onclose = (event) => {
			if (stopped) return;
			onConnected(false, event.reason);
			retry = setTimeout(connect, RETRY_MS);
		};
	}

	connect();
	return () => {
		stopped = true;
		clearTimeout(retry);
		socket.close();
	};
}
