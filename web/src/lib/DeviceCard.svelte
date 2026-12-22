<script lang="ts">
	import type { Snippet } from 'svelte';
	import { moveDevice, renameDevice, type Device, type Measure } from './api';
	import { capitalized, measuredBy, withUnit } from './levels';

	type Props = {
		device: Device;
		connected: boolean;
		onerror: (message: string) => void;
		controls?: Snippet;
		children?: Snippet;
	};
	let { device, connected, onerror, controls, children }: Props = $props();

	let renaming = $state(false);
	let moving = $state(false);

	function level(measure: Measure) {
		const value = device.levels![measure]!;
		return value === null ? 'not reported yet' : withUnit(measure, value);
	}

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

	async function saveRoom(event: SubmitEvent & { currentTarget: HTMLFormElement }) {
		event.preventDefault();
		onerror('');
		const room = String(new FormData(event.currentTarget).get('room')).trim();
		try {
			await moveDevice(device.id, room || null);
			moving = false;
		} catch (reason) {
			onerror((reason as Error).message);
		}
	}
</script>

<li>
	<div class="top">
		<span class="name" id="name-{device.id}">{device.name}</span>
		<span class="edits">
			<button class="edit quiet" aria-label="Rename {device.name}" disabled={!connected} onclick={() => (renaming = true)}>
				Rename
			</button>
			<button
				class="edit quiet"
				aria-label="Move {device.name} to a room"
				disabled={!connected}
				onclick={() => (moving = true)}
			>
				Move
			</button>
		</span>
	</div>
	{#if controls}
		<div class="controls">
			{@render controls()}
		</div>
	{/if}
	{#each measuredBy(device) as measure (measure)}
		<p>{capitalized(measure)}: {level(measure)}</p>
	{/each}
	{#if renaming}
		<form onsubmit={saveName}>
			<input type="text" name="name" aria-label="New name for {device.name}" value={device.name} />
			<button type="submit">Save</button>
			<button type="button" onclick={() => (renaming = false)}>Cancel</button>
		</form>
	{/if}
	{#if moving}
		<form onsubmit={saveRoom}>
			<input
				type="text"
				name="room"
				list="rooms"
				placeholder="No room"
				aria-label="Room of {device.name}"
				value={device.room ?? ''}
			/>
			<button type="submit">Save</button>
			<button type="button" onclick={() => (moving = false)}>Cancel</button>
		</form>
	{/if}
	{@render children?.()}
</li>

<style>
	li {
		display: flex;
		flex-direction: column;
		gap: 0.875rem;
		padding: 1.125rem 1.25rem 1.25rem;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--surface);
		box-shadow: var(--shadow);
		transition:
			background 0.3s,
			border-color 0.3s;
	}
	li:has(:global(button[role='switch'][aria-checked='true'])) {
		border-color: color-mix(in srgb, var(--accent) 45%, var(--line));
		background: linear-gradient(160deg, var(--glow), var(--surface) 70%);
	}
	.top {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5rem;
	}
	.name {
		font-size: 1.0625rem;
		font-weight: 650;
	}
	.edits {
		display: flex;
		flex: none;
	}
	.edit {
		min-height: 1.75rem;
		padding: 0.125rem 0.625rem;
		font-size: 0.8125rem;
	}
	.controls {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.75rem;
	}
	p {
		margin: 0;
		color: var(--muted);
		font-size: 0.9375rem;
		font-weight: 550;
	}
	p + p {
		margin-top: -0.5rem;
	}
	form {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
	}
	form input {
		flex: 1 1 100%;
		min-width: 0;
	}
</style>
