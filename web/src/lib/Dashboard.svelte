<script lang="ts">
	import { onMount } from 'svelte';
	import { followHome, type Home } from './api';
	import Automations from './Automations.svelte';
	import Button from './Button.svelte';
	import Light from './Light.svelte';
	import Place from './Place.svelte';

	let home = $state<Home>();
	// Stryker disable next-line BooleanLiteral: not shown before the first update, which sets it.
	let connected = $state(false);
	let lostBecause = $state<string>();
	let error = $state('');

	onMount(() =>
		followHome(
			(latest) => (home = latest),
			(isConnected, reason) => {
				connected = isConnected;
				lostBecause = reason;
			}
		)
	);
</script>

<main>
	<h1>Home</h1>

	{#if error}
		<p class="notice error" role="alert">{error}</p>
	{/if}

	{#if !home}
		{#if lostBecause}
			<p class="notice" role="status">Cannot load the home: {lostBecause}</p>
		{:else}
			<p>Connecting…</p>
		{/if}
	{:else}
		{#if !connected}
			<p class="notice" role="status">
				Connection lost{lostBecause ? `: ${lostBecause}` : ''}. Showing the last known state.
			</p>
		{/if}
		<ul>
			{#each home.devices as device (device.id)}
				{#if device.kind === 'light'}
					<Light light={device} {connected} onerror={(message) => (error = message)} />
				{:else}
					<Button button={device} {connected} onerror={(message) => (error = message)} />
				{/if}
			{:else}
				<li>No devices yet.</li>
			{/each}
		</ul>
		<Automations
			automations={home.automations}
			devices={home.devices}
			{connected}
			onerror={(message) => (error = message)}
		/>
		<Place place={home.place} {connected} onerror={(message) => (error = message)} />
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
	.notice {
		padding: 0.75rem;
		border-radius: 0.5rem;
		background: light-dark(#eee, #333);
	}
	.error {
		background: light-dark(#fde7e7, #5a1f1f);
	}
</style>
