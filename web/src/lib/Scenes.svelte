<script lang="ts">
	import { addScene, applyScene, changeScene, removeScene, type Device, type SavedScene, type Scene } from './api';
	import { COMMANDS, WARM_WHITE, commandOf, commandsOf, ordered, whiteOf, type CommandType } from './commands';
	import { capitalized } from './levels';
	import { HIGHEST, LOWEST } from './Thermostat.svelte';

	type Props = {
		scenes: SavedScene[];
		devices: Device[];
		connected: boolean;
		onerror: (message: string) => void;
	};
	let { scenes, devices, connected, onerror }: Props = $props();

	type Draft = { device: string; type: CommandType | ''; percent: number; target: number; kelvin: number };
	let editing = $state<{ id?: number; name: string; drafts: Draft[] }>();
	let applying = $state<number>();

	let controlled = $derived(devices.filter((device) => commandsOf(device).length));

	function nameOf(id: string) {
		return devices.find((device) => device.id === id)?.name ?? id;
	}

	function describe(scene: Scene) {
		return capitalized(scene.steps.map(({ device, command }) => ordered(command, nameOf(device))).join(', '));
	}

	function edit(scene?: SavedScene) {
		const drafts = controlled.map(({ id }) => {
			const command = scene?.steps.find((step) => step.device === id)?.command;
			return { device: id, type: '', percent: 100, target: 20, kelvin: WARM_WHITE, ...command } satisfies Draft;
		});
		editing = { id: scene?.id, name: scene?.name ?? '', drafts };
	}

	async function attempt(action: () => Promise<unknown>) {
		onerror('');
		try {
			await action();
			return true;
		} catch (reason) {
			onerror((reason as Error).message);
			return false;
		}
	}

	async function save(event: SubmitEvent) {
		event.preventDefault();
		const { id, name, drafts } = editing!;
		const steps = drafts.flatMap(({ device, type, percent, target, kelvin }) =>
			type ? [{ device, command: commandOf(type, percent, target, kelvin) }] : []
		);
		const scene = { name, steps };
		if (await attempt(() => (id === undefined ? addScene(scene) : changeScene(id, scene)))) editing = undefined;
	}

	async function apply(id: number) {
		applying = id;
		await attempt(() => applyScene(id));
		applying = undefined;
	}
</script>

<section class="panel" aria-labelledby="scenes-title">
	<h2 id="scenes-title">Scenes</h2>
	<ul>
		{#each scenes as scene (scene.id)}
			<li>
				<p>
					<strong>{scene.name}</strong>
					<span>{describe(scene)}</span>
				</p>
				<button
					class="small"
					aria-label="Apply {scene.name}"
					disabled={!connected || applying !== undefined}
					onclick={() => apply(scene.id)}
				>
					Apply
				</button>
				<button class="small quiet" aria-label="Edit scene {scene.name}" disabled={!connected} onclick={() => edit(scene)}>
					Edit
				</button>
				<button
					class="small quiet"
					aria-label="Delete scene {scene.name}"
					disabled={!connected}
					onclick={() => attempt(() => removeScene(scene.id))}
				>
					Delete
				</button>
			</li>
		{:else}
			<li class="muted">No scenes yet.</li>
		{/each}
	</ul>
	{#if editing}
		<form onsubmit={save}>
			<label for="scene-name">Scene name</label>
			<input id="scene-name" type="text" bind:value={editing.name} />
			{#each controlled as device, index (device.id)}
				{@const draft = editing.drafts.find((draft) => draft.device === device.id)}
				{@const white = whiteOf(device)}
				{#if draft}
					<label for="scene-device-{index}">{device.name}</label>
					<div class="setting">
						<select id="scene-device-{index}" bind:value={draft.type}>
							<option value="">Leave as it is</option>
							{#each commandsOf(device) as type (type)}
								<option value={type}>{COMMANDS[type]}</option>
							{/each}
						</select>
						{#if draft.type === 'set_brightness' || draft.type === 'set_position'}
							<input
								type="number"
								aria-label="{device.name} percentage"
								min={draft.type === 'set_brightness' ? 1 : 0}
								max="100"
								required
								bind:value={draft.percent}
							/>
						{:else if draft.type === 'set_target'}
							<input
								type="number"
								aria-label="{device.name} temperature"
								min={LOWEST}
								max={HIGHEST}
								step="0.5"
								required
								bind:value={draft.target}
							/>
						{:else if draft.type === 'set_color_temperature' && white}
							<input
								type="number"
								aria-label="{device.name} color temperature"
								min={white.warmest}
								max={white.coolest}
								step="100"
								required
								bind:value={draft.kelvin}
							/>
						{/if}
					</div>
				{/if}
			{/each}
			<div class="form-buttons">
				<button type="submit" disabled={!connected}>Save scene</button>
				<button type="button" onclick={() => (editing = undefined)}>Cancel</button>
			</div>
		</form>
	{/if}
	<button class="add" disabled={!connected || editing !== undefined} onclick={() => edit()}>Add a scene</button>
</section>

<style>
	section {
		display: flex;
		flex-direction: column;
		gap: 1rem;
	}
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	li {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.75rem 0;
		border-top: 1px solid var(--line);
	}
	li:first-child {
		border-top: 0;
		padding-top: 0;
	}
	li p {
		flex: 1;
		display: flex;
		flex-direction: column;
		gap: 0.125rem;
		margin: 0;
	}
	li span {
		color: var(--muted);
		font-size: 0.9375rem;
	}
	.small {
		min-height: 2rem;
		padding: 0.25rem 0.75rem;
		font-size: 0.875rem;
	}
	form {
		display: grid;
		grid-template-columns: fit-content(45%) minmax(0, 1fr);
		gap: 0.625rem 1rem;
		align-items: center;
		padding: 1rem;
		border-radius: var(--radius-small);
		background: var(--surface-sunk);
	}
	form input,
	form select {
		background: var(--surface);
	}
	.setting {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
	}
	.setting select {
		flex: 1 10rem;
		min-width: 0;
	}
	.setting input {
		flex: 0 1 6rem;
		min-width: 0;
	}
	.form-buttons {
		grid-column: 1 / -1;
		display: flex;
		gap: 0.5rem;
		margin-top: 0.25rem;
	}
	.add {
		align-self: flex-start;
	}
	@media (max-width: 30rem) {
		li {
			flex-wrap: wrap;
		}
		li p {
			flex-basis: 100%;
		}
	}
</style>
