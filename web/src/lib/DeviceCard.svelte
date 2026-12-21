<script lang="ts">
	import type { Snippet } from 'svelte';
	import { renameDevice, type Device } from './api';

	type Props = {
		device: Device;
		connected: boolean;
		onerror: (message: string) => void;
		controls: Snippet;
		children?: Snippet;
	};
	let { device, connected, onerror, controls, children }: Props = $props();

	let renaming = $state(false);

	/** The name shown here changes only when the live feed says so. */
	async function saveName(event: SubmitEvent & { currentTarget: HTMLFormElement }) {
		event.preventDefault();
		onerror('');
		const name = String(new FormData(event.currentTarget).get('name'));
		try {
			await renameDevice(device.id, name);
			renaming = false;
		} catch (reason) {
			onerror((reason as Error).message);
		}
	}
</script>

<li>
	<span id="name-{device.id}">{device.name}</span>
	<button class="rename" aria-label="Rename {device.name}" disabled={!connected} onclick={() => (renaming = true)}>
		Rename
	</button>
	{@render controls()}
	{#if renaming}
		<form onsubmit={saveName}>
			<input type="text" name="name" aria-label="New name for {device.name}" value={device.name} />
			<button type="submit">Save</button>
			<button type="button" onclick={() => (renaming = false)}>Cancel</button>
		</form>
	{/if}
	{@render children?.()}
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
	form {
		display: flex;
		gap: 0.5rem;
		width: 100%;
	}
	form input {
		flex: 1;
	}
</style>
