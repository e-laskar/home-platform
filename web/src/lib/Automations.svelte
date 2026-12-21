<script lang="ts">
	import {
		addAutomation,
		changeAutomation,
		removeAutomation,
		type Automation,
		type Command,
		type Device,
		type Press,
		type SavedAutomation,
		type SunEvent,
		type Trigger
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
	let triggerType = $state<Trigger['type']>();

	type TriggerFields = Partial<{
		device: string;
		press: Press;
		at: string;
		event: SunEvent;
		offsetMinutes: number;
	}>;

	function nameOf(id: string) {
		return devices.find((device) => device.id === id)?.name ?? id;
	}

	function when(trigger: Trigger) {
		if (trigger.type === 'press') return `When ${nameOf(trigger.device)} gets a ${trigger.press} press`;
		if (trigger.type === 'time') return `At ${trigger.at}`;
		const minutes = trigger.offsetMinutes;
		const offset = minutes < 0 ? `${-minutes} minutes before ` : minutes > 0 ? `${minutes} minutes after ` : 'At ';
		return `${offset}${trigger.event}`;
	}

	function describe({ trigger, action }: Automation) {
		const light = nameOf(action.device);
		const then =
			action.command.type === 'set_brightness'
				? `set ${light} to ${action.command.percent}%`
				: `${action.command.type === 'turn_on' ? 'turn on' : 'turn off'} ${light}`;
		return `${when(trigger)}, ${then}`;
	}

	function edit(next: Editing) {
		editing = next;
		command = next.automation?.action.command.type;
		triggerType = next.automation?.trigger.type;
	}

	function fieldsOf(trigger?: Trigger): TriggerFields | undefined {
		return trigger;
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
		const trigger: Trigger =
			triggerType === 'time'
				? { type: 'time', at: field('at') }
				: triggerType === 'sun'
					? { type: 'sun', event: field('event') as SunEvent, offsetMinutes: Number(field('offset')) }
					: { type: 'press', device: field('button'), press: field('press') as Press };
		return {
			name: field('name'),
			trigger,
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
		{@const trigger = fieldsOf(editing.automation?.trigger)}
		<form onsubmit={save}>
			<label for="automation-name">Name</label>
			<input id="automation-name" type="text" name="name" value={editing.automation?.name} />
			<label for="automation-trigger">Trigger</label>
			<select id="automation-trigger" bind:value={triggerType}>
				<option value="press">A button press</option>
				<option value="time">A time of day</option>
				<option value="sun">Sunrise or sunset</option>
			</select>
			{#if triggerType === 'time'}
				<label for="automation-time">Time</label>
				<input id="automation-time" type="time" name="at" value={trigger?.at} />
			{:else if triggerType === 'sun'}
				<label for="automation-sun">Sun</label>
				<select id="automation-sun" name="event" value={trigger?.event}>
					<option value="sunrise">Sunrise</option>
					<option value="sunset">Sunset</option>
				</select>
				<label for="automation-offset">Minutes after (negative: before)</label>
				<input
					id="automation-offset"
					type="number"
					name="offset"
					min="-720"
					max="720"
					value={trigger?.offsetMinutes ?? 0}
				/>
			{:else}
				<label for="automation-button">Button</label>
				<select id="automation-button" name="button" value={trigger?.device}>
					{#each buttons as button (button.id)}
						<option value={button.id}>{button.name}</option>
					{/each}
				</select>
				<label for="automation-press">Press</label>
				<select id="automation-press" name="press" value={trigger?.press}>
					<option value="short">Short press</option>
					<option value="double">Double press</option>
					<option value="long">Long press</option>
				</select>
			{/if}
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
