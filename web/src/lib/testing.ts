import { vi } from 'vitest';

/** Stands in for the browser's WebSocket, so tests decide what the server does. */
export class FakeSocket {
	static all: FakeSocket[] = [];
	static get latest() {
		return FakeSocket.all.at(-1)!;
	}

	onmessage?: (message: { data: string }) => void;
	onclose?: ((event: { reason: string }) => void) | null;

	constructor(public url: string) {
		FakeSocket.all.push(this);
	}

	close() {
		this.onclose?.({ reason: '' });
	}
}

export const fetchMock = vi.fn<typeof fetch>();

export function installFakes() {
	vi.useFakeTimers();
	FakeSocket.all = [];
	fetchMock.mockReset();
	vi.stubGlobal('WebSocket', FakeSocket);
	vi.stubGlobal('fetch', fetchMock);
}

export function removeFakes() {
	vi.unstubAllGlobals();
	vi.useRealTimers();
}
