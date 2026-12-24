<script lang="ts">
	import { sendCommand, type Command, type Light, type Plug } from './api';
	import DeviceCard from './DeviceCard.svelte';
	import Slider from './Slider.svelte';
	import { whiteOf } from './commands';

	type Props = {
		light: Light | Plug;
		connected: boolean;
		/** Called with the reason when a command fails, and with '' when a new one starts. */
		onerror: (message: string) => void;
	};
	let { light, connected, onerror }: Props = $props();

	let switching = $state(false);
	let brightness = $derived(light.kind === 'light' ? light.brightness : null);
	let white = $derived(whiteOf(light as Light));
	let shown = $derived.by(() => {
		if (!light.on) return 'Off';
		const at = brightness === null ? 'On' : `On at ${brightness}%`;
		return white === null ? at : `${at} · ${white.kelvin} K`;
	});

	/** The light shown here is left alone: only the live feed says what is true. */
	async function send(command: Command): Promise<Light | Plug | undefined> {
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

	async function dim(percent: number) {
		const confirmed = await send({ type: 'set_brightness', percent });
		return ((confirmed ?? light) as Light).brightness!;
	}

	/** Setting the color temperature also turns the light on, so it is offered while off too. */
	async function warm(kelvin: number) {
		const confirmed = await send({ type: 'set_color_temperature', kelvin });
		return ((confirmed ?? light) as Light).white!.kelvin;
	}
</script>

<DeviceCard device={light} {connected} {onerror}>
	{#snippet controls()}
		<span class="state">
			{shown}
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
	{#if brightness !== null}
		<Slider value={brightness} min={1} label="{light.name} brightness" disabled={!connected || !light.on} send={dim} />
	{/if}
	{#if white !== null}
		<Slider
			value={white.kelvin}
			min={white.warmest}
			max={white.coolest}
			step={100}
			warmth
			label="{light.name} color temperature"
			disabled={!connected}
			send={warm}
		/>
	{/if}
</DeviceCard>

<style>
	.state {
		color: var(--muted);
		font-size: 0.9375rem;
		font-weight: 550;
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
