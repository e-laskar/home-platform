/** Mirrors `DeviceDto` in crates/adapters/http. */
export type Device = (Light | Plug | Cover | Thermostat | Button | Sensor | Climate) & {
	room?: string;
	levels?: Partial<Record<Measure, number | null>>;
};

export type Measure = 'temperature' | 'humidity' | 'battery';
export type Crossing = 'above' | 'below';

export type Climate = {
	id: string;
	name: string;
	kind: 'climate';
};

export type Light = {
	id: string;
	name: string;
	kind: 'light';
	on: boolean;
	/** Percentage, or null if the light cannot be dimmed. */
	brightness: number | null;
	/** Its white, or null (or left out) if it has no white tones to set. */
	white?: White | null;
	/** Milliseconds since the Unix epoch. */
	reportedAt: number;
};

/** The color temperature of a light and the range it takes, in kelvins. */
export type White = { kelvin: number; warmest: number; coolest: number };

export type Plug = {
	id: string;
	name: string;
	kind: 'plug';
	on: boolean;
	reportedAt: number;
};

export type Cover = {
	id: string;
	name: string;
	kind: 'cover';
	open: boolean;
	position: number | null;
	reportedAt: number;
};

export type Thermostat = {
	id: string;
	name: string;
	kind: 'thermostat';
	target: number;
	reportedAt: number;
};

export type Press = 'short' | 'double' | 'long';

export type Button = {
	id: string;
	name: string;
	kind: 'button';
	/** The names of its buttons, if it has several. */
	buttons?: string[];
	lastPress: { press: Press; button?: string; at: number } | null;
};

export type Reading = 'open' | 'closed' | 'motion' | 'no_motion';

export type Sensor = {
	id: string;
	name: string;
	kind: 'contact' | 'motion';
	lastReading: { reading: Reading; at: number } | null;
};

export type SunEvent = 'sunrise' | 'sunset';
export type Trigger =
	| { type: 'press'; device: string; button?: string; press: Press }
	| { type: 'sensor'; device: string; reading: Reading }
	| { type: 'lasting'; device: string; reading: Reading; minutes: number }
	| { type: 'level'; device: string; measure: Measure; crossing: Crossing; threshold: number }
	| { type: 'time'; at: string }
	| { type: 'sun'; event: SunEvent; offsetMinutes: number };
export type Weekday = 'monday' | 'tuesday' | 'wednesday' | 'thursday' | 'friday' | 'saturday' | 'sunday';
export type Condition =
	| { type: 'between'; from: string; to: string }
	| { type: 'light'; device: string; on: boolean }
	| { type: 'sensor'; device: string; reading: Reading }
	| { type: 'level'; device: string; measure: Measure; side: Crossing; threshold: number }
	| { type: 'days'; days: Weekday[] };
export type Automation = {
	name: string;
	triggers: Trigger[];
	action: { devices: string[]; command: Command; alert?: string; scene?: number };
	conditions: Condition[];
};

export type SavedAutomation = Automation & { id: number };

export type Place = { latitude: number; longitude: number; timeZone: string };
export type Scene = { name: string; steps: { device: string; command: Command }[] };
export type SavedScene = Scene & { id: number };

export type Home = {
	devices: Device[];
	automations: SavedAutomation[];
	scenes: SavedScene[];
	place: Place | null;
	alerts: boolean;
	backups: BackupStatus;
};

export type BackupStatus = {
	/** Whether nightly backups have a folder to go to. */
	drive: boolean;
	/** The day of the newest nightly backup, as YYYY-MM-DD. */
	lastGood: string | null;
	/** The last nightly backup, if it failed. `at` is in milliseconds since the Unix epoch. */
	lastFailure: { at: number; reason: string } | null;
};

export type Change =
	| { type: 'light'; on: boolean; brightness: number | null; kelvin?: number | null }
	| { type: 'plug'; on: boolean }
	| { type: 'cover'; open: boolean; position: number | null }
	| { type: 'thermostat'; target: number }
	| { type: 'press'; press: Press; button?: string }
	| { type: 'reading'; reading: Reading }
	| { type: 'level'; measure: Measure; value: number };
export type Cause = { type: 'dashboard' } | { type: 'device' } | { type: 'automation'; id: number; name: string };
export type HistoryEntry = { id: number; device: string; at: number; change: Change; cause: Cause };

export const HISTORY_PAGE = 50;

export type Command =
	| { type: 'turn_on' }
	| { type: 'turn_off' }
	| { type: 'set_brightness'; percent: number }
	| { type: 'brighten'; percent: number }
	| { type: 'dim'; percent: number }
	| { type: 'open' }
	| { type: 'close' }
	| { type: 'stop' }
	| { type: 'set_position'; percent: number }
	| { type: 'set_target'; target: number }
	| { type: 'set_color_temperature'; kelvin: number; percent?: number };

export type Sky = 'clear' | 'partly_cloudy' | 'cloudy' | 'fog' | 'rain' | 'snow' | 'storm';
/** Temperatures are in °C, humidity and chances in %, wind in km/h, rain in mm, and times those of the home. */
export type Weather = {
	at: string;
	temperature: number;
	feelsLike: number;
	humidity: number;
	wind: number;
	gusts: number;
	sky: Sky;
	isDay: boolean;
	/** The week that starts today. */
	days: DayForecast[];
};
export type DayForecast = {
	/** As YYYY-MM-DD. */
	date: string;
	sky: Sky;
	lowest: number;
	highest: number;
	rainChance: number | null;
	rain: number;
	wind: number;
	gusts: number;
	uv: number | null;
	sunrise: string;
	sunset: string;
	hours: HourForecast[];
};
export type HourForecast = {
	at: string;
	temperature: number;
	sky: Sky;
	isDay: boolean;
	rainChance: number | null;
	rain: number;
	wind: number;
};

const RETRY_MS = 1000;
/** How long the home has to answer: away from it, its address may take minutes to fail on its own. */
const ANSWER_MS = 5000;
const UNREACHABLE = 'The home cannot be reached';

export type Access = { password: boolean; loggedIn: boolean };

export async function loadAccess(): Promise<Access> {
	const response = await send('GET', '/api/access', undefined, UNREACHABLE, AbortSignal.timeout(ANSWER_MS));
	return response.json();
}

export async function choosePassword(password: string): Promise<void> {
	await send('POST', '/api/access/setup', { password }, 'Choosing the password failed');
}

export async function logIn(password: string): Promise<void> {
	await send('POST', '/api/access/login', { password }, 'Logging in failed');
}

export async function logOut(): Promise<void> {
	await send('POST', '/api/access/logout', {}, 'Logging out failed');
}

export async function logOutEverywhere(): Promise<void> {
	await send('POST', '/api/access/logout-everywhere', {}, 'Logging out failed');
}

/** Returns the state the device confirmed. Throws an Error with a readable message if it failed. */
export async function sendCommand<T extends Device>(id: string, command: Command): Promise<T> {
	const path = `/api/devices/${encodeURIComponent(id)}/commands`;
	const response = await send('POST', path, command, 'The command failed');
	return response.json();
}

/** Returns the renamed device. Throws an Error with a readable message if it failed. */
export async function renameDevice(id: string, name: string): Promise<Device> {
	const path = `/api/devices/${encodeURIComponent(id)}/name`;
	const response = await send('PUT', path, { name }, 'The rename failed');
	return response.json();
}

export async function moveDevice(id: string, room: string | null): Promise<void> {
	const path = `/api/devices/${encodeURIComponent(id)}/room`;
	await send('PUT', path, { room }, 'The move failed');
}

export async function switchRoomLights(room: string, on: boolean): Promise<void> {
	await send('POST', '/api/rooms/lights', { room, on }, 'The command failed');
}

export async function pressButton(id: string, press: Press, button?: string): Promise<void> {
	const path = `/api/simulator/${encodeURIComponent(id)}`;
	await send('POST', path, { type: 'press', press, button }, 'The press failed');
}

export async function addAutomation(automation: Automation): Promise<SavedAutomation> {
	const response = await send('POST', '/api/automations', automation, 'Saving the automation failed');
	return response.json();
}

export async function changeAutomation(id: number, automation: Automation): Promise<SavedAutomation> {
	const response = await send('PUT', `/api/automations/${id}`, automation, 'Saving the automation failed');
	return response.json();
}

export async function removeAutomation(id: number): Promise<void> {
	await send('DELETE', `/api/automations/${id}`, {}, 'Deleting the automation failed');
}

export async function setPlace(place: Place): Promise<Place> {
	const response = await send('PUT', '/api/place', place, 'Saving the location failed');
	return response.json();
}

export async function addScene(scene: Scene): Promise<void> {
	await send('POST', '/api/scenes', scene, 'Saving the scene failed');
}

export async function changeScene(id: number, scene: Scene): Promise<void> {
	await send('PUT', `/api/scenes/${id}`, scene, 'Saving the scene failed');
}

export async function removeScene(id: number): Promise<void> {
	await send('DELETE', `/api/scenes/${id}`, undefined, 'Deleting the scene failed');
}

export async function applyScene(id: number): Promise<void> {
	await send('POST', `/api/scenes/${id}/apply`, undefined, 'Applying the scene failed');
}

export async function sendTestAlert(): Promise<void> {
	await send('POST', '/api/alerts/test', undefined, 'Sending the test alert failed');
}

export async function loadWeather(): Promise<Weather> {
	const response = await send('GET', '/api/weather', undefined, 'Loading the weather failed');
	return response.json();
}

export async function loadHistory(device?: string, before?: number): Promise<HistoryEntry[]> {
	const query = new URLSearchParams();
	if (device) query.set('device', device);
	if (before !== undefined) query.set('before', String(before));
	const path = query.size ? `/api/history?${query}` : '/api/history';
	const response = await send('GET', path, undefined, 'Loading the history failed');
	return (await response.json()).entries;
}

async function send(
	method: string,
	path: string,
	body: object | undefined,
	failed: string,
	signal?: AbortSignal
): Promise<Response> {
	let response: Response;
	try {
		const init =
			body === undefined
				? { method, signal }
				: { method, headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) };
		response = await fetch(path, init);
	} catch {
		throw new Error(UNREACHABLE);
	}
	if (!response.ok) {
		// Stryker disable next-line ArrowFunction: `?.` below treats null and undefined alike.
		const reply = await response.json().catch(() => null);
		throw new Error(reply?.message ?? failed);
	}
	return response;
}

/**
 * Follows the live feed and reconnects when it drops. Every message holds all
 * devices and automations, so nothing is missed across a reconnection. Returns a stop function.
 */
export function followHome(
	onHome: (home: Home) => void,
	onConnected: (connected: boolean, reason: string) => void
): () => void {
	let socket: WebSocket;
	let retry: ReturnType<typeof setTimeout> | undefined;
	let late: ReturnType<typeof setTimeout> | undefined;
	let stopped = false;

	function connect() {
		const scheme = location.protocol === 'https:' ? 'wss' : 'ws';
		socket = new WebSocket(`${scheme}://${location.host}/api/live`);
		clearTimeout(late);
		late = setTimeout(() => socket.close(), ANSWER_MS);
		socket.onmessage = (message) => {
			clearTimeout(late);
			onConnected(true, '');
			onHome(JSON.parse(message.data));
		};
		socket.onclose = (event) => {
			clearTimeout(late);
			if (stopped) return;
			onConnected(false, event.reason);
			retry = setTimeout(connect, RETRY_MS);
		};
	}

	/** A phone that slept, or changed network, may hold a connection that is dead without knowing it. */
	function reconnect() {
		if (document.hidden) return;
		clearTimeout(retry);
		socket.onclose = null;
		socket.close();
		connect();
	}

	connect();
	document.addEventListener('visibilitychange', reconnect);
	window.addEventListener('online', reconnect);
	return () => {
		stopped = true;
		document.removeEventListener('visibilitychange', reconnect);
		window.removeEventListener('online', reconnect);
		clearTimeout(retry);
		socket.close();
	};
}
