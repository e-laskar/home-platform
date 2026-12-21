<script lang="ts">
	import { pressButton, type Button, type Press } from './api';
	import DeviceCard from './DeviceCard.svelte';

	type Props = {
		button: Button;
		connected: boolean;
		onerror: (message: string) => void;
	};
	let { button, connected, onerror }: Props = $props();

	const presses: [Press, string][] = [
		['short', 'Short'],
		['double', 'Double'],
		['long', 'Long']
	];

	let lastPress = $derived.by(() => {
		if (!button.lastPress) return 'Never pressed';
		const [, shown] = presses.find(([press]) => press === button.lastPress!.press)!;
		return `${shown} press at ${timeOfDay(button.lastPress.at)}`;
	});

	function timeOfDay(millisSinceEpoch: number) {
		const time = new Date(millisSinceEpoch);
		const twoDigits = (value: number) => String(value).padStart(2, '0');
		return [time.getHours(), time.getMinutes(), time.getSeconds()].map(twoDigits).join(':');
	}

	async function press(press: Press) {
		onerror('');
		try {
			await pressButton(button.id, press);
		} catch (reason) {
			onerror((reason as Error).message);
		}
	}
</script>

<DeviceCard device={button} {connected} {onerror}>
	{#snippet controls()}
		<span class="state">{lastPress}</span>
	{/snippet}
	<div class="presses">
		{#each presses as [kind, shown] (kind)}
			<button aria-label="{shown} press on {button.name}" disabled={!connected} onclick={() => press(kind)}>
				{shown} press
			</button>
		{/each}
	</div>
</DeviceCard>

<style>
	.state {
		margin-left: auto;
	}
	.presses {
		display: flex;
		gap: 0.5rem;
		width: 100%;
	}
</style>
