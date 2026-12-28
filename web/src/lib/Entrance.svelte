<script lang="ts">
	import { onMount } from 'svelte';
	import { choosePassword, loadAccess, logIn, type Access } from './api';
	import Dashboard from './Dashboard.svelte';

	let access = $state<Access>();
	let error = $state('');
	let password = $state('');
	let again = $state('');
	let waiting = $state(false);

	const RETRY_MS = 2000;
	let retry: ReturnType<typeof setTimeout> | undefined;
	let closed = false;

	async function open() {
		try {
			access = await loadAccess();
			error = '';
		} catch (failure) {
			error = (failure as Error).message;
			if (!closed) retry = setTimeout(open, RETRY_MS);
		}
	}

	onMount(() => {
		open();
		return () => {
			closed = true;
			clearTimeout(retry);
		};
	});

	async function enter(event: SubmitEvent, known: Access) {
		event.preventDefault();
		if (!known.password && password !== again) {
			error = 'The two passwords differ';
			return;
		}
		waiting = true;
		try {
			await (known.password ? logIn(password) : choosePassword(password));
			access = { ...known, loggedIn: true };
		} catch (failure) {
			error = (failure as Error).message;
			password = '';
			again = '';
		} finally {
			waiting = false;
		}
	}

	function loggedOut() {
		password = '';
		error = '';
		access = { password: true, loggedIn: false };
	}
</script>

{#if access?.loggedIn}
	<Dashboard onloggedout={loggedOut} />
{:else}
	<main>
		<div class="panel">
			<svg class="house" viewBox="0 0 24 24" aria-hidden="true">
				<path d="M3 10.5 12 3l9 7.5V20a1 1 0 0 1-1 1h-5v-6h-6v6H4a1 1 0 0 1-1-1z" />
			</svg>
			{#if access}
				{@const known = access}
				<h1>{known.password ? 'Log in' : 'Choose the password of the home'}</h1>
				<p class="muted">
					{known.password ? 'Enter the password of the home.' : 'Everyone in the household will log in with it, once per device.'}
				</p>
				<form onsubmit={(event) => enter(event, known)}>
					<label>
						Password
						<input
							type="password"
							bind:value={password}
							autocomplete={known.password ? 'current-password' : 'new-password'}
						/>
					</label>
					{#if !known.password}
						<label>
							Password again
							<input type="password" bind:value={again} autocomplete="new-password" />
						</label>
					{/if}
					<button class="primary" disabled={waiting}>{known.password ? 'Log in' : 'Choose this password'}</button>
				</form>
			{:else if !error}
				<p class="muted">Opening…</p>
			{/if}
			{#if error}
				<p class="notice error" role="alert">{error}</p>
				{#if !access}
					<p class="muted">Trying again…</p>
				{/if}
			{/if}
		</div>
	</main>
{/if}

<style>
	main {
		display: grid;
		place-items: center;
		min-height: 100dvh;
		padding: 1.25rem;
		box-sizing: border-box;
	}
	.panel {
		display: flex;
		flex-direction: column;
		gap: 1rem;
		box-sizing: border-box;
		width: 100%;
		max-width: 24rem;
		padding: 2rem 1.75rem;
	}
	.house {
		width: 2.75rem;
		height: 2.75rem;
		padding: 0.625rem;
		border-radius: 0.875rem;
		background: var(--accent-soft);
		fill: var(--accent);
	}
	h1 {
		font-size: 1.5rem;
	}
	p {
		margin: 0;
	}
	form {
		display: flex;
		flex-direction: column;
		gap: 0.875rem;
	}
	label {
		display: flex;
		flex-direction: column;
		gap: 0.375rem;
	}
	form button {
		margin-top: 0.25rem;
		min-height: 2.75rem;
	}
</style>
