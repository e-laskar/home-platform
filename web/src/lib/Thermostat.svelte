<script lang="ts" module>
	export const LOWEST = 5;
	export const HIGHEST = 35;
	const STEP = 0.5;
</script>

<script lang="ts">
	import { sendCommand, type Thermostat } from './api';
	import DeviceCard from './DeviceCard.svelte';

	type Props = {
		thermostat: Thermostat;
		connected: boolean;
		onerror: (message: string) => void;
	};
	let { thermostat, connected, onerror }: Props = $props();

	let setting = $state(false);

	async function change(by: number) {
		onerror('');
		setting = true;
		const target = Math.min(HIGHEST, Math.max(LOWEST, thermostat.target + by));
		try {
			await sendCommand(thermostat.id, { type: 'set_target', target });
		} catch (reason) {
			onerror((reason as Error).message);
		}
		setting = false;
	}
</script>

<DeviceCard device={thermostat} {connected} {onerror}>
	{#snippet controls()}
		<span class="state">Set to {thermostat.target} °C</span>
		<span class="changes">
			<button
				type="button"
				aria-label="Lower {thermostat.name}"
				disabled={!connected || setting || thermostat.target <= LOWEST}
				onclick={() => change(-STEP)}
			>
				−
			</button>
			<button
				type="button"
				aria-label="Raise {thermostat.name}"
				disabled={!connected || setting || thermostat.target >= HIGHEST}
				onclick={() => change(STEP)}
			>
				+
			</button>
		</span>
	{/snippet}
</DeviceCard>

<style>
	.state {
		color: var(--muted);
		font-size: 0.9375rem;
		font-weight: 550;
	}
	.changes {
		display: flex;
		gap: 0.375rem;
	}
	button {
		min-width: 2.25rem;
	}
</style>
