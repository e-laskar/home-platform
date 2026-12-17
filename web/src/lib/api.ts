/** Mirrors `DeviceDto` in crates/adapters/http. */
export type Device = {
	id: string;
	name: string;
	on: boolean;
	/** Milliseconds since the Unix epoch. */
	reportedAt: number;
};

const RETRY_MS = 1000;

/** Sends a command. Throws an Error with a readable message if it failed. */
export async function sendCommand(id: string, type: 'turn_on' | 'turn_off'): Promise<void> {
	let response: Response;
	try {
		response = await fetch(`/api/devices/${encodeURIComponent(id)}/commands`, {
			method: 'POST',
			headers: { 'content-type': 'application/json' },
			body: JSON.stringify({ type })
		});
	} catch {
		throw new Error('The server cannot be reached');
	}
	if (!response.ok) {
		// Stryker disable next-line ArrowFunction: `?.` below treats null and undefined alike.
		const body = await response.json().catch(() => null);
		throw new Error(body?.message ?? 'The command failed');
	}
}

/**
 * Follows the live feed and reconnects when it drops. Every message holds all
 * devices, so nothing is missed across a reconnection. Returns a stop function.
 */
export function followDevices(
	onDevices: (devices: Device[]) => void,
	onConnected: (connected: boolean) => void
): () => void {
	let socket: WebSocket;
	let retry: ReturnType<typeof setTimeout> | undefined;
	let stopped = false;

	function connect() {
		const scheme = location.protocol === 'https:' ? 'wss' : 'ws';
		socket = new WebSocket(`${scheme}://${location.host}/api/live`);
		socket.onmessage = (message) => {
			onConnected(true);
			onDevices(JSON.parse(message.data));
		};
		socket.onclose = () => {
			if (stopped) return;
			onConnected(false);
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
