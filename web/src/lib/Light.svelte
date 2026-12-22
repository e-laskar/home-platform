<script lang="ts" module>
	export const DIM_DELAY_MS = 300;
</script>

<script lang="ts">
	import { onDestroy } from 'svelte';
	import { sendCommand, type Command, type Light } from './api';
	import DeviceCard from './DeviceCard.svelte';

	type Props = {
		light: Light;
		connected: boolean;
		/** Called with the reason when a command fails, and with '' when a new one starts. */
		onerror: (message: string) => void;
	};
	let { light, connected, onerror }: Props = $props();

	let switching = $state(false);
	let dimmable = $derived(connected && light.on);

	/** The light shown here is left alone: only the live feed says what is true. */
	async function send(command: Command): Promise<Light | undefined> {
		onerror('');
		try {
			return await sendCommand(light.id, command);
		} catch (reason) {
			onerror((reason as Error).message);
		}
	}

	async function toggle() {
		switching = true;
		await send({ type: light.on ? 'turn_off' : 'turn_on' });
		switching = false;
	}

	async function dim(slider: HTMLInputElement, percent: number) {
		const confirmed = await send({ type: 'set_brightness', percent });
		// The slider already moved, so put it where the light really is.
		slider.value = String((confirmed ?? light).brightness);
	}

	let settling: ReturnType<typeof setTimeout> | undefined;

	function dimOnceSettled(slider: HTMLInputElement) {
		const percent = slider.valueAsNumber;
		clearTimeout(settling);
		settling = setTimeout(() => dimmable && dim(slider, percent), DIM_DELAY_MS);
	}

	onDestroy(() => clearTimeout(settling));
</script>

<DeviceCard device={light} {connected} {onerror}>
	{#snippet controls()}
		<span class="state">
			{#if !light.on}Off{:else if light.brightness === null}On{:else}On at {light.brightness}%{/if}
		</span>
		<button
			role="switch"
			aria-checked={light.on}
			aria-labelledby="name-{light.id}"
			aria-busy={switching}
			disabled={!connected || switching}
			onclick={toggle}
		>
			<span class="thumb"></span>
		</button>
	{/snippet}
	{#if light.brightness !== null}
		<input
			type="range"
			min="1"
			max="100"
			value={light.brightness}
			aria-label="{light.name} brightness"
			disabled={!dimmable}
			onchange={(event) => dimOnceSettled(event.currentTarget)}
		/>
	{/if}
</DeviceCard>

<style>
	.state {
		color: var(--muted);
		font-size: 0.9375rem;
		font-weight: 550;
	}
	input[type='range'] {
		width: 100%;
		margin: 0.25rem 0;
	}
	button[role='switch'] {
		flex: none;
		width: 3.25rem;
		height: 1.875rem;
		min-height: 0;
		padding: 0.1875rem;
		border: 0;
		border-radius: 999px;
		background: var(--off);
		justify-content: flex-start;
		transition: background 0.2s;
	}
	button[role='switch']:hover:not(:disabled) {
		background: color-mix(in srgb, var(--off) 85%, var(--text));
	}
	button[role='switch'][aria-checked='true'] {
		background: var(--accent);
	}
	button[role='switch'][aria-checked='true']:hover:not(:disabled) {
		background: color-mix(in srgb, var(--accent) 88%, black);
	}
	.thumb {
		display: block;
		width: 1.5rem;
		height: 1.5rem;
		border-radius: 50%;
		background: white;
		box-shadow: 0 1px 3px #0000004d;
		transition: transform 0.2s;
	}
	button[aria-checked='true'] .thumb {
		transform: translateX(1.375rem);
	}
</style>
