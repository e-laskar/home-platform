<script lang="ts">
	import { onMount } from 'svelte';
	import { choosePassword, loadAccess, logIn, type Access } from './api';
	import Dashboard from './Dashboard.svelte';

	let access = $state<Access>();
	let error = $state('');
	let password = $state('');
	let again = $state('');
	let waiting = $state(false);

	async function open() {
		try {
			access = await loadAccess();
		} catch (failure) {
			error = (failure as Error).message;
		}
	}

	onMount(open);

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

	function retry() {
		error = '';
		open();
	}
</script>

{#if access?.loggedIn}
	<Dashboard onloggedout={loggedOut} />
{:else}
	<main>
		{#if access}
			{@const known = access}
			<h1>{known.password ? 'Log in' : 'Choose the password of the home'}</h1>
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
				<button disabled={waiting}>{known.password ? 'Log in' : 'Choose this password'}</button>
			</form>
		{:else if !error}
			<p>Opening…</p>
		{/if}
		{#if error}
			<p class="notice error" role="alert">{error}</p>
			{#if !access}
				<button type="button" onclick={retry}>Try again</button>
			{/if}
		{/if}
	</main>
{/if}
