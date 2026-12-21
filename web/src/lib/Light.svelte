<script lang="ts" module>
	export const DIM_DELAY_MS = 300;
</script>

<script lang="ts">
	import { onDestroy } from 'svelte';
	import { renameDevice, sendCommand, type Command, type Device } from './api';

	type Props = {
		light: Device;
		connected: boolean;
		/** Called with the reason when a command fails, and with '' when a new one starts. */
		onerror: (message: string) => void;
	};
	let { light, connected, onerror }: Props = $props();

	let switching = $state(false);
	let dimmable = $derived(connected && light.on);

	/** The light shown here is left alone: only the live feed says what is true. */
	async function send(command: Command): Promise<Device | undefined> {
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

	let renaming = $state(false);

	/** The name shown here changes only when the live feed says so. */
	async function saveName(event: SubmitEvent & { currentTarget: HTMLFormElement }) {
		event.preventDefault();
		onerror('');
		const name = String(new FormData(event.currentTarget).get('name'));
		try {
			await renameDevice(light.id, name);
			renaming = false;
		} catch (reason) {
			onerror((reason as Error).message);
		}
	}
</script>

<li>
	<span id="name-{light.id}">{light.name}</span>
	<button class="rename" aria-label="Rename {light.name}" disabled={!connected} onclick={() => (renaming = true)}>
		Rename
	</button>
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
	{#if renaming}
		<form onsubmit={saveName}>
			<input type="text" name="name" aria-label="New name for {light.name}" value={light.name} />
			<button type="submit">Save</button>
			<button type="button" onclick={() => (renaming = false)}>Cancel</button>
		</form>
	{/if}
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
</li>

<style>
	li {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem 1rem;
		padding: 0.75rem 0;
		border-bottom: 1px solid light-dark(#ddd, #444);
	}
	.state {
		margin-left: auto;
	}
	input[type='range'] {
		width: 100%;
		margin: 0.25rem 0;
	}
	form {
		display: flex;
		gap: 0.5rem;
		width: 100%;
	}
	form input {
		flex: 1;
	}
	button[role='switch'] {
		width: 3.5rem;
		height: 2rem;
		padding: 0.25rem;
		border: 0;
		border-radius: 1rem;
		background: #767676;
		cursor: pointer;
	}
	button[role='switch'][aria-checked='true'] {
		background: #1a7f37;
	}
	button[role='switch']:disabled {
		opacity: 0.5;
		cursor: default;
	}
	.thumb {
		display: block;
		width: 1.5rem;
		height: 1.5rem;
		border-radius: 50%;
		background: white;
	}
	button[aria-checked='true'] .thumb {
		margin-left: auto;
	}
</style>
