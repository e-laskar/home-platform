<script lang="ts">
	import { onMount } from 'svelte';
	import { followHome, logOut, logOutEverywhere, type Home } from './api';
	import Automations from './Automations.svelte';
	import Button from './Button.svelte';
	import History from './History.svelte';
	import Light from './Light.svelte';
	import Place from './Place.svelte';

	let { onloggedout }: { onloggedout: () => void } = $props();

	let home = $state<Home>();
	// Stryker disable next-line BooleanLiteral: not shown before the first update, which sets it.
	let connected = $state(false);
	let lostBecause = $state<string>();
	let error = $state('');
	let page = $state(pageOf(window.location.hash));

	function pageOf(hash: string) {
		return hash === '#history' ? 'history' : 'home';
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

	function open(event: MouseEvent, next: 'home' | 'history') {
		event.preventDefault();
		error = '';
		page = next;
		window.location.hash = next === 'history' ? 'history' : '';
	}
</script>

<main>
	<h1>Home</h1>
	<nav>
		<a href="#home" aria-current={page === 'home' ? 'page' : undefined} onclick={(event) => open(event, 'home')}>Home</a>
		<a href="#history" aria-current={page === 'history' ? 'page' : undefined} onclick={(event) => open(event, 'history')}>
			History
		</a>
		<button type="button" onclick={() => leave(false)}>Log out</button>
		<button type="button" onclick={() => leave(true)}>Log out everywhere</button>
	</nav>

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
		{#if page === 'history'}
			<History {home} onerror={(message) => (error = message)} />
		{:else}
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
	nav {
		display: flex;
		gap: 1rem;
	}
	nav a[aria-current='page'] {
		font-weight: bold;
		text-decoration: none;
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
