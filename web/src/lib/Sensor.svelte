<script lang="ts">
	import type { Reading, Sensor } from './api';
	import DeviceCard from './DeviceCard.svelte';

	type Props = {
		sensor: Sensor;
		connected: boolean;
		onerror: (message: string) => void;
	};
	let { sensor, connected, onerror }: Props = $props();

	const SHOWN: Record<Reading, string> = {
		open: 'Open',
		closed: 'Closed',
		motion: 'Motion',
		no_motion: 'No motion'
	};

	let lastReading = $derived.by(() => {
		if (!sensor.lastReading) return 'Nothing reported yet';
		const { reading, at } = sensor.lastReading;
		const since = new Date(at).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
		return `${SHOWN[reading]} since ${since}`;
	});
</script>

<DeviceCard device={sensor} {connected} {onerror}>
	{#snippet controls()}
		<span>{lastReading}</span>
	{/snippet}
</DeviceCard>

<style>
	span {
		color: var(--muted);
		font-size: 0.9375rem;
		font-weight: 550;
	}
</style>
