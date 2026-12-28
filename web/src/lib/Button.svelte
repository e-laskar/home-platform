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
		const on = button.lastPress.button ? ` on ${button.lastPress.button}` : '';
		return `${shown} press${on} at ${timeOfDay(button.lastPress.at)}`;
	});

	function timeOfDay(millisSinceEpoch: number) {
		const time = new Date(millisSinceEpoch);
		const twoDigits = (value: number) => String(value).padStart(2, '0');
		return [time.getHours(), time.getMinutes(), time.getSeconds()].map(twoDigits).join(':');
	}

	async function press(press: Press, which?: string) {
		onerror('');
		try {
			await pressButton(button.id, press, which);
		} catch (reason) {
			onerror((reason as Error).message);
		}
	}
</script>

<DeviceCard device={button} {connected} {onerror}>
	{#snippet controls()}
		<span class="state">{lastPress}</span>
	{/snippet}
	{#if button.buttons}
		{#each button.buttons as which (which)}
			<div class="presses">
				<span class="which">{which}</span>
				{#each presses.filter(([kind]) => kind !== 'double') as [kind, shown] (kind)}
					<button
						aria-label="{shown} press on {which} of {button.name}"
						disabled={!connected}
						onclick={() => press(kind, which)}
					>
						{shown}
					</button>
				{/each}
			</div>
		{/each}
	{:else}
		<div class="presses">
			{#each presses as [kind, shown] (kind)}
				<button aria-label="{shown} press on {button.name}" disabled={!connected} onclick={() => press(kind)}>
					{shown}
				</button>
			{/each}
		</div>
	{/if}
</DeviceCard>

<style>
	.state {
		color: var(--muted);
		font-size: 0.9375rem;
		font-weight: 550;
	}
	.presses {
		display: flex;
		flex-wrap: wrap;
		gap: 0.375rem;
	}
	.which {
		flex: 1;
		align-self: center;
	}
	.presses button {
		flex: 1;
		padding-inline: 0.625rem;
		font-size: 0.875rem;
		white-space: nowrap;
	}
</style>
