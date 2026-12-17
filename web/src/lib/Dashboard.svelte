<script lang="ts">
	import { onMount } from 'svelte';
	import { followDevices, sendCommand, type Device } from './api';

	let devices = $state<Device[]>();
	// Stryker disable next-line BooleanLiteral: not shown before the first update, which sets it.
	let connected = $state(false);
	let pending = $state<Record<string, boolean>>({});
	let error = $state('');

	onMount(() =>
		followDevices(
			(latest) => (devices = latest),
			(isConnected) => (connected = isConnected)
		)
	);

	/** `devices` is left alone here: only the live feed says what is true. */
	async function toggle(device: Device) {
		error = '';
		pending[device.id] = true;
		try {
			await sendCommand(device.id, device.on ? 'turn_off' : 'turn_on');
		} catch (reason) {
			error = (reason as Error).message;
		} finally {
			pending[device.id] = false;
		}
	}
</script>

<main>
	<h1>Home</h1>

	{#if error}
		<p class="notice error" role="alert">{error}</p>
	{/if}

	{#if !devices}
		<p>Connecting…</p>
	{:else}
		{#if !connected}
			<p class="notice" role="status">Connection lost. Showing the last known state.</p>
		{/if}
		<ul>
			{#each devices as device (device.id)}
				<li>
					<span id="name-{device.id}">{device.name}</span>
					<span class="state">{device.on ? 'On' : 'Off'}</span>
					<button
						role="switch"
						aria-checked={device.on}
						aria-labelledby="name-{device.id}"
						aria-busy={pending[device.id] ?? false}
						disabled={!connected || pending[device.id]}
						onclick={() => toggle(device)}
					>
						<span class="thumb"></span>
					</button>
				</li>
			{:else}
				<li>No devices yet.</li>
			{/each}
		</ul>
	{/if}
</main>

<style>
	:global(:root) {
		color-scheme: light dark;
		font-family: system-ui, sans-serif;
	}
	main {
		max-width: 32rem;
		margin: 0 auto;
		padding: 1.5rem 1rem;
	}
	ul {
		list-style: none;
		padding: 0;
	}
	li {
		display: flex;
		align-items: center;
		gap: 1rem;
		padding: 0.75rem 0;
		border-bottom: 1px solid light-dark(#ddd, #444);
	}
	.state {
		margin-left: auto;
	}
	.notice {
		padding: 0.75rem;
		border-radius: 0.5rem;
		background: light-dark(#eee, #333);
	}
	.error {
		background: light-dark(#fde7e7, #5a1f1f);
	}
	button {
		width: 3.5rem;
		height: 2rem;
		padding: 0.25rem;
		border: 0;
		border-radius: 1rem;
		background: #767676;
		cursor: pointer;
	}
	button[aria-checked='true'] {
		background: #1a7f37;
	}
	button:disabled {
		opacity: 0.5;
		cursor: default;
	}
	.thumb {
		display: block;
		width: 1.5rem;
		height: 1.5rem;
		border-radius: 50%;
		background: white;
	}
	button[aria-checked='true'] .thumb {
		margin-left: auto;
	}
</style>
