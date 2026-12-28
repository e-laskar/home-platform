<script lang="ts">
	import { onMount } from 'svelte';
	import { followHome, logOut, logOutEverywhere, type Device, type Home } from './api';
	import Alerts from './Alerts.svelte';
	import Automations from './Automations.svelte';
	import Backups from './Backups.svelte';
	import Button from './Button.svelte';
	import Cover from './Cover.svelte';
	import DeviceCard from './DeviceCard.svelte';
	import History from './History.svelte';
	import Light from './Light.svelte';
	import Place from './Place.svelte';
	import RoomLights from './RoomLights.svelte';
	import Scenes from './Scenes.svelte';
	import Sensor from './Sensor.svelte';
	import Thermostat from './Thermostat.svelte';
	import Weather from './Weather.svelte';

	let { onloggedout }: { onloggedout: () => void } = $props();

	let home = $state<Home>();
	// Stryker disable next-line BooleanLiteral: not shown before the first update, which sets it.
	let connected = $state(false);
	let lostBecause = $state<string>();
	let error = $state('');
	let page = $state(pageOf(window.location.hash));

	function roomsOf(devices: Device[]) {
		return [...new Set(devices.flatMap((device) => device.room ?? []))].sort();
	}

	function groupsOf(rooms: string[], devices: Device[]) {
		const roomless = devices.filter((device) => !device.room);
		const groups = rooms.map((room) => ({ room, devices: devices.filter((device) => device.room === room) }));
		return roomless.length ? [...groups, { room: undefined, devices: roomless }] : groups;
	}

	type Page = 'home' | 'weather' | 'history';

	function pageOf(hash: string): Page {
		return hash === '#history' ? 'history' : hash === '#weather' ? 'weather' : 'home';
	}

	onMount(() => {
		const follow = () => (page = pageOf(window.location.hash));
		window.addEventListener('hashchange', follow);
		const stop = followHome(
			(latest) => (home = latest),
			(isConnected, reason) => {
				connected = isConnected;
				lostBecause = reason;
			}
		);
		return () => {
			window.removeEventListener('hashchange', follow);
			stop();
		};
	});

	async function leave(everywhere: boolean) {
		try {
			await (everywhere ? logOutEverywhere() : logOut());
			onloggedout();
		} catch (failure) {
			error = (failure as Error).message;
		}
	}

	function open(event: MouseEvent, next: Page) {
		event.preventDefault();
		error = '';
		page = next;
		window.location.hash = next === 'home' ? '' : next;
	}
</script>

<main>
	<header>
		<h1>Home</h1>
		<div class="account">
			<button type="button" class="quiet" onclick={() => leave(false)}>Log out</button>
			<button type="button" class="quiet" onclick={() => leave(true)}>Log out everywhere</button>
		</div>
	</header>
	<nav>
		<a href="#home" aria-current={page === 'home' ? 'page' : undefined} onclick={(event) => open(event, 'home')}>
			<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 10.5 12 4l8 6.5V20h-5.5v-6h-5v6H4z" /></svg>
			Home
		</a>
		<a href="#weather" aria-current={page === 'weather' ? 'page' : undefined} onclick={(event) => open(event, 'weather')}>
			<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 18.5a4 4 0 0 1-.5-7.97 5.5 5.5 0 0 1 10.6-1.3A4.7 4.7 0 0 1 17 18.5z" /></svg>
			Weather
		</a>
		<a href="#history" aria-current={page === 'history' ? 'page' : undefined} onclick={(event) => open(event, 'history')}>
			<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="8.5" /><path d="M12 7v5l3.5 2" /></svg>
			History
		</a>
	</nav>

	{#if error}
		<p class="notice error" role="alert">{error}</p>
	{/if}

	{#if !home}
		{#if lostBecause}
			<p class="notice" role="status">Cannot load the home: {lostBecause}</p>
		{:else}
			<p class="muted">Connecting…</p>
		{/if}
	{:else}
		{#if !connected}
			<p class="notice" role="status">
				Connection lost{lostBecause ? `: ${lostBecause}` : ''}. Showing the last known state.
			</p>
		{/if}
		{#if page === 'history'}
			<History {home} onerror={(message) => (error = message)} />
		{:else if page === 'weather'}
			<Weather place={home.place} />
		{:else}
		{@const rooms = roomsOf(home.devices)}
		<datalist id="rooms">
			{#each rooms as room (room)}
				<option value={room}></option>
			{/each}
		</datalist>
		{#each groupsOf(rooms, home.devices) as { room, devices } (room)}
			<section class="room" aria-label={room ?? (rooms.length ? 'Other devices' : 'Devices')}>
				{#if rooms.length}
					{@const lights = devices.filter((device) => device.kind === 'light')}
					<div class="room-header">
						<h2>{room ?? 'Other devices'}</h2>
						{#if room && lights.length}
							<RoomLights {room} {lights} {connected} onerror={(message) => (error = message)} />
						{/if}
					</div>
				{/if}
				<ul class="devices">
					{#each devices as device (device.id)}
						{#if device.kind === 'light' || device.kind === 'plug'}
							<Light light={device} {connected} onerror={(message) => (error = message)} />
						{:else if device.kind === 'cover'}
							<Cover cover={device} {connected} onerror={(message) => (error = message)} />
						{:else if device.kind === 'thermostat'}
							<Thermostat thermostat={device} {connected} onerror={(message) => (error = message)} />
						{:else if device.kind === 'button'}
							<Button button={device} {connected} onerror={(message) => (error = message)} />
						{:else if device.kind === 'climate'}
							<DeviceCard {device} {connected} onerror={(message) => (error = message)} />
						{:else}
							<Sensor sensor={device} {connected} onerror={(message) => (error = message)} />
						{/if}
					{/each}
				</ul>
			</section>
		{:else}
			<p class="panel muted">No devices yet.</p>
		{/each}
		<Scenes
			scenes={home.scenes}
			devices={home.devices}
			{connected}
			onerror={(message) => (error = message)}
		/>
		<div class="panels">
			<Automations
				automations={home.automations}
				scenes={home.scenes}
				devices={home.devices}
				{connected}
				onerror={(message) => (error = message)}
			/>
			<div class="settings">
				<Place place={home.place} {connected} onerror={(message) => (error = message)} />
				<Alerts available={home.alerts} {connected} onerror={(message) => (error = message)} />
				<Backups status={home.backups} />
			</div>
		</div>
		{/if}
	{/if}
</main>

<style>
	main {
		display: flex;
		flex-direction: column;
		gap: 1.25rem;
		max-width: 64rem;
		margin: 0 auto;
		padding: 2rem 1.25rem 3rem;
	}
	header {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 0.5rem;
	}
	h1 {
		font-size: 2rem;
	}
	.account {
		display: flex;
		gap: 0.25rem;
	}
	.account button {
		padding-inline: 0.625rem;
		font-size: 0.875rem;
	}
	nav {
		display: flex;
		align-self: flex-start;
		gap: 0.25rem;
		padding: 0.25rem;
		border: 1px solid var(--line);
		border-radius: 999px;
		background: var(--surface);
	}
	nav a {
		padding: 0.375rem 1.125rem;
		border-radius: 999px;
		color: var(--muted);
		font-weight: 600;
		text-decoration: none;
		transition:
			background 0.15s,
			color 0.15s;
	}
	nav a:hover {
		color: var(--text);
	}
	nav a[aria-current='page'] {
		background: var(--text);
		color: var(--page);
	}
	.room {
		display: grid;
		gap: 0.75rem;
	}
	.room-header {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 0.5rem 1rem;
		min-height: 2rem;
	}
	.devices {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(17rem, 1fr));
		gap: 1rem;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	nav svg {
		display: none;
	}
	.panels {
		display: grid;
		grid-template-columns: minmax(0, 3fr) minmax(0, 2fr);
		align-items: start;
		gap: 1rem;
	}
	.settings {
		display: grid;
		gap: 1rem;
	}
	@media (max-width: 48rem) {
		main {
			padding: calc(1.25rem + env(safe-area-inset-top)) 1rem calc(5.5rem + env(safe-area-inset-bottom));
		}
		nav {
			position: fixed;
			inset: auto 0 0;
			z-index: 1;
			gap: 0;
			padding: 0.375rem 1rem calc(0.375rem + env(safe-area-inset-bottom));
			border-width: 1px 0 0;
			border-radius: 0;
		}
		nav a {
			display: grid;
			flex: 1;
			justify-items: center;
			gap: 0.125rem;
			padding: 0.375rem;
			border-radius: var(--radius-small);
			font-size: 0.75rem;
		}
		nav a[aria-current='page'] {
			background: var(--accent-soft);
			color: var(--text);
		}
		nav svg {
			display: block;
			width: 1.5rem;
			height: 1.5rem;
			fill: none;
			stroke: currentColor;
			stroke-width: 1.75;
			stroke-linecap: round;
			stroke-linejoin: round;
		}
		h1 {
			font-size: 1.625rem;
		}
		.account button {
			min-height: 2rem;
			padding-inline: 0.5rem;
			font-size: 0.8125rem;
		}
		.panels {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
