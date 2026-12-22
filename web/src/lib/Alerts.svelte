<script lang="ts">
	import { sendTestAlert } from './api';

	type Props = {
		available: boolean;
		connected: boolean;
		onerror: (message: string) => void;
	};
	let { available, connected, onerror }: Props = $props();

	let sent = $state(false);

	async function check() {
		onerror('');
		sent = false;
		try {
			await sendTestAlert();
			sent = true;
		} catch (reason) {
			onerror((reason as Error).message);
		}
	}
</script>

<section class="panel" aria-labelledby="alerts-title">
	<h2 id="alerts-title">Alerts</h2>
	{#if available}
		<p class="muted">Automations can send alerts to the phones of the home.</p>
		<button type="button" disabled={!connected} onclick={check}>Send a test alert</button>
		{#if sent}
			<p role="status">Sent: it should appear on the phones.</p>
		{/if}
	{:else}
		<p class="muted">Not set up yet: the installation guide says how to get alerts on the phones.</p>
	{/if}
</section>

<style>
	section {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 1rem;
	}
	p {
		margin: 0;
		font-size: 0.9375rem;
	}
</style>
