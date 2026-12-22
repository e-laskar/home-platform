<script lang="ts">
	import { sendCommand, type Command, type Cover } from './api';
	import DeviceCard from './DeviceCard.svelte';
	import Slider from './Slider.svelte';

	type Props = {
		cover: Cover;
		connected: boolean;
		onerror: (message: string) => void;
	};
	let { cover, connected, onerror }: Props = $props();

	async function send(command: Command): Promise<Cover> {
		onerror('');
		try {
			return await sendCommand(cover.id, command);
		} catch (reason) {
			onerror((reason as Error).message);
			return cover;
		}
	}

	async function moveTo(percent: number) {
		const confirmed = await send({ type: 'set_position', percent });
		return confirmed.position!;
	}
</script>

<DeviceCard device={cover} {connected} {onerror}>
	{#snippet controls()}
		<span class="state">
			{#if !cover.open}Closed{:else if cover.position === null}Open{:else}Open at {cover.position}%{/if}
		</span>
		<span class="moves">
			<button type="button" aria-label="Open {cover.name}" disabled={!connected} onclick={() => send({ type: 'open' })}>
				Open
			</button>
			<button type="button" aria-label="Stop {cover.name}" disabled={!connected} onclick={() => send({ type: 'stop' })}>
				Stop
			</button>
			<button type="button" aria-label="Close {cover.name}" disabled={!connected} onclick={() => send({ type: 'close' })}>
				Close
			</button>
		</span>
	{/snippet}
	{#if cover.position !== null}
		<Slider value={cover.position} min={0} label="{cover.name} position" disabled={!connected} send={moveTo} />
	{/if}
</DeviceCard>

<style>
	.state {
		color: var(--muted);
		font-size: 0.9375rem;
		font-weight: 550;
	}
	.moves {
		display: flex;
		gap: 0.25rem;
	}
	button {
		min-height: 2rem;
		padding: 0.25rem 0.625rem;
		font-size: 0.875rem;
	}
</style>
