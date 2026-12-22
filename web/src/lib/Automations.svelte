<script lang="ts">
	import {
		addAutomation,
		changeAutomation,
		removeAutomation,
		type Automation,
		type Command,
		type Condition,
		type Device,
		type Press,
		type SavedAutomation,
		type SunEvent,
		type Trigger,
		type Weekday
	} from './api';

	const WEEKDAYS: Weekday[] = ['monday', 'tuesday', 'wednesday', 'thursday', 'friday', 'saturday', 'sunday'];

	type Props = {
		automations: SavedAutomation[];
		devices: Device[];
		connected: boolean;
		onerror: (message: string) => void;
	};
	let { automations, devices, connected, onerror }: Props = $props();

	let buttons = $derived(devices.filter((device) => device.kind === 'button'));
	let lights = $derived(devices.filter((device) => device.kind === 'light'));

	type Only = { between: boolean; light: boolean; days: boolean };
	type Editing = { id?: number; automation?: Automation; only: Only };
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

	function capitalized(day: Weekday) {
		return day[0].toUpperCase() + day.slice(1);
	}

	function only(condition: Condition) {
		if (condition.type === 'between') return `only between ${condition.from} and ${condition.to}`;
		if (condition.type === 'light') return `only if ${nameOf(condition.device)} is ${condition.on ? 'on' : 'off'}`;
		return `only on ${condition.days.map(capitalized).join(' and ')}`;
	}

	function describe({ trigger, action, conditions }: Automation) {
		const light = nameOf(action.device);
		const then =
			action.command.type === 'set_brightness'
				? `set ${light} to ${action.command.percent}%`
				: `${action.command.type === 'turn_on' ? 'turn on' : 'turn off'} ${light}`;
		return [when(trigger), then, ...conditions.map(only)].join(', ');
	}

	function conditionOf<T extends Condition['type']>(automation: Automation | undefined, type: T) {
		return automation?.conditions.find(
			(condition): condition is Extract<Condition, { type: T }> => condition.type === type
		);
	}

	function edit(next: { id?: number; automation?: Automation }) {
		const has = (type: Condition['type']) => conditionOf(next.automation, type) !== undefined;
		editing = { ...next, only: { between: has('between'), light: has('light'), days: has('days') } };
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
		const { only } = editing!;
		const conditions: Condition[] = [];
		if (only.between) conditions.push({ type: 'between', from: field('from'), to: field('to') });
		if (only.light) conditions.push({ type: 'light', device: field('checked-light'), on: field('state') === 'on' });
		if (only.days) conditions.push({ type: 'days', days: fields.getAll('day') as Weekday[] });
		return {
			name: field('name'),
			trigger,
			action: { device: field('light'), command: chosen },
			conditions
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

<section class="panel" aria-labelledby="automations-title">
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
					class="small"
					aria-label="Edit {automation.name}"
					disabled={!connected}
					onclick={() => edit({ id: automation.id, automation })}
				>
					Edit
				</button>
				<button class="small quiet" aria-label="Delete {automation.name}" disabled={!connected} onclick={() => remove(automation.id)}>
					Delete
				</button>
			</li>
		{:else}
			<li class="muted">No automations yet.</li>
		{/each}
	</ul>
	{#if editing}
		{@const trigger = fieldsOf(editing.automation?.trigger)}
		{@const between = conditionOf(editing.automation, 'between')}
		{@const checkedLight = conditionOf(editing.automation, 'light')}
		{@const days = conditionOf(editing.automation, 'days')}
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
			<label class="condition"><input type="checkbox" bind:checked={editing.only.between} /> Only between</label>
			{#if editing.only.between}
				<label for="condition-from">From</label>
				<input id="condition-from" type="time" name="from" value={between?.from} />
				<label for="condition-to">To</label>
				<input id="condition-to" type="time" name="to" value={between?.to} />
			{/if}
			<label class="condition"><input type="checkbox" bind:checked={editing.only.light} /> Only if a light is</label>
			{#if editing.only.light}
				<label for="condition-light">Checked light</label>
				<select id="condition-light" name="checked-light" value={checkedLight?.device}>
					{#each lights as light (light.id)}
						<option value={light.id}>{light.name}</option>
					{/each}
				</select>
				<label for="condition-state">State</label>
				<select id="condition-state" name="state" value={checkedLight?.on === false ? 'off' : 'on'}>
					<option value="on">On</option>
					<option value="off">Off</option>
				</select>
			{/if}
			<label class="condition"><input type="checkbox" bind:checked={editing.only.days} /> Only on</label>
			{#if editing.only.days}
				<fieldset class="days">
					<legend>Days</legend>
					{#each WEEKDAYS as day (day)}
						<label>
							<input type="checkbox" name="day" value={day} checked={days?.days.includes(day)} />
							{capitalized(day)}
						</label>
					{/each}
				</fieldset>
			{/if}
			<div class="form-buttons">
				<button type="submit" disabled={!connected}>Save automation</button>
				<button type="button" onclick={() => (editing = undefined)}>Cancel</button>
			</div>
		</form>
	{/if}
	<button class="primary add" disabled={!connected || editing !== undefined} onclick={() => edit({})}>
		Add an automation
	</button>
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
		grid-template-columns: auto 1fr;
		gap: 0.625rem 1rem;
		align-items: center;
		padding: 1rem;
		border-radius: var(--radius-small);
		background: var(--surface-sunk);
	}
	form input:not([type='checkbox']),
	form select {
		background: var(--surface);
	}
	.condition {
		grid-column: 1 / -1;
		display: flex;
		align-items: center;
		gap: 0.5rem;
		margin-top: 0.25rem;
		color: var(--text);
	}
	.days {
		grid-column: 1 / -1;
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 1rem;
		margin: 0;
	}
	.days label {
		display: flex;
		align-items: center;
		gap: 0.375rem;
		color: var(--text);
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
