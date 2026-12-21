<script lang="ts">
	import {
		addAutomation,
		changeAutomation,
		removeAutomation,
		type Automation,
		type Command,
		type Device,
		type SavedAutomation
	} from './api';

	type Props = {
		automations: SavedAutomation[];
		devices: Device[];
		connected: boolean;
		onerror: (message: string) => void;
	};
	let { automations, devices, connected, onerror }: Props = $props();

	let buttons = $derived(devices.filter((device) => device.kind === 'button'));
	let lights = $derived(devices.filter((device) => device.kind === 'light'));

	type Editing = { id?: number; automation?: Automation };
	let editing = $state<Editing>();
	let command = $state<Command['type']>();

	function nameOf(id: string) {
		return devices.find((device) => device.id === id)?.name ?? id;
	}

	function describe({ trigger, action }: Automation) {
		const light = nameOf(action.device);
		const then =
			action.command.type === 'set_brightness'
				? `set ${light} to ${action.command.percent}%`
				: `${action.command.type === 'turn_on' ? 'turn on' : 'turn off'} ${light}`;
		return `When ${nameOf(trigger.device)} gets a ${trigger.press} press, ${then}`;
	}

	function edit(next: Editing) {
		editing = next;
		command = next.automation?.action.command.type;
	}

	function percentOf(initial?: Command) {
		return initial?.type === 'set_brightness' ? initial.percent : 100;
	}

	function automationFrom(form: HTMLFormElement): Automation {
		const fields = new FormData(form);
		const field = (name: string) => String(fields.get(name));
		const type = field('command') as Command['type'];
		const chosen: Command =
			type === 'set_brightness' ? { type, percent: Number(field('percent')) } : { type };
		return {
			name: field('name'),
			trigger: { device: field('button'), press: field('press') as Automation['trigger']['press'] },
			action: { device: field('light'), command: chosen }
		};
	}

	async function save(event: SubmitEvent & { currentTarget: HTMLFormElement }) {
		event.preventDefault();
		onerror('');
		const automation = automationFrom(event.currentTarget);
		try {
			await (editing!.id === undefined
				? addAutomation(automation)
				: changeAutomation(editing!.id, automation));
			editing = undefined;
		} catch (reason) {
			onerror((reason as Error).message);
		}
	}

	async function remove(id: number) {
		onerror('');
		try {
			await removeAutomation(id);
		} catch (reason) {
			onerror((reason as Error).message);
		}
	}
</script>

<section aria-labelledby="automations-title">
	<h2 id="automations-title">Automations</h2>
	<ul>
		{#each automations as automation (automation.id)}
			{@const sentence = describe(automation)}
			<li>
				<p>
					<strong>{automation.name}</strong>
					<span>{sentence}</span>
				</p>
				<button
					aria-label="Edit {automation.name}"
					disabled={!connected}
					onclick={() => edit({ id: automation.id, automation })}
				>
					Edit
				</button>
				<button aria-label="Delete {automation.name}" disabled={!connected} onclick={() => remove(automation.id)}>
					Delete
				</button>
			</li>
		{:else}
			<li>No automations yet.</li>
		{/each}
	</ul>
	{#if editing}
		<form onsubmit={save}>
			<label for="automation-name">Name</label>
			<input id="automation-name" type="text" name="name" value={editing.automation?.name} />
			<label for="automation-button">Button</label>
			<select id="automation-button" name="button" value={editing.automation?.trigger.device}>
				{#each buttons as button (button.id)}
					<option value={button.id}>{button.name}</option>
				{/each}
			</select>
			<label for="automation-press">Press</label>
			<select id="automation-press" name="press" value={editing.automation?.trigger.press}>
				<option value="short">Short press</option>
				<option value="double">Double press</option>
				<option value="long">Long press</option>
			</select>
			<label for="automation-light">Light</label>
			<select id="automation-light" name="light" value={editing.automation?.action.device}>
				{#each lights as light (light.id)}
					<option value={light.id}>{light.name}</option>
				{/each}
			</select>
			<label for="automation-command">Command</label>
			<select id="automation-command" name="command" bind:value={command}>
				<option value="turn_on">Turn on</option>
				<option value="turn_off">Turn off</option>
				<option value="set_brightness">Set the brightness</option>
			</select>
			{#if command === 'set_brightness'}
				<label for="automation-percent">Brightness</label>
				<input
					id="automation-percent"
					type="number"
					name="percent"
					min="1"
					max="100"
					value={percentOf(editing.automation?.action.command)}
				/>
			{/if}
			<div class="form-buttons">
				<button type="submit" disabled={!connected}>Save automation</button>
				<button type="button" onclick={() => (editing = undefined)}>Cancel</button>
			</div>
		</form>
	{/if}
	<button disabled={!connected || editing !== undefined} onclick={() => edit({})}>Add an automation</button>
</section>

<style>
	ul {
		list-style: none;
		padding: 0;
	}
	li {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.5rem 0;
	}
	li p {
		flex: 1;
		display: flex;
		flex-direction: column;
		margin: 0;
	}
	form {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 0.5rem 1rem;
		align-items: center;
		margin-bottom: 0.75rem;
	}
	.form-buttons {
		grid-column: 1 / -1;
		display: flex;
		gap: 0.5rem;
	}
</style>
