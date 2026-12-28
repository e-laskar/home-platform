<script lang="ts">
	import {
		addAutomation,
		changeAutomation,
		removeAutomation,
		type Automation,
		type Command,
		type Condition,
		type Crossing,
		type Device,
		type Measure,
		type Press,
		type Reading,
		type SavedAutomation,
		type SavedScene,
		type Sensor,
		type SunEvent,
		type Trigger,
		type Weekday
	} from './api';
	import { COMMAND_TYPES, COMMANDS, TAKES, WARM_WHITE, commandOf, hasWhiteTones, ordered } from './commands';
	import { capitalized, measuredBy, withUnit } from './levels';
	import { HIGHEST, LOWEST } from './Thermostat.svelte';

	const WEEKDAYS: Weekday[] = ['monday', 'tuesday', 'wednesday', 'thursday', 'friday', 'saturday', 'sunday'];

	const HAPPENS: Record<Reading, string> = {
		open: 'opens',
		closed: 'closes',
		motion: 'detects motion',
		no_motion: 'stops detecting motion'
	};
	const LASTS: Record<Reading, string> = {
		open: 'has been open',
		closed: 'has been closed',
		motion: 'has detected motion',
		no_motion: 'has detected no motion'
	};
	const EXPECTED: Record<Reading, string> = {
		open: 'is open',
		closed: 'is closed',
		motion: 'detects motion',
		no_motion: 'detects no motion'
	};
	const READINGS: Record<'contact' | 'motion', Reading[]> = {
		contact: ['open', 'closed'],
		motion: ['motion', 'no_motion']
	};

	const CROSSES: Record<Crossing, string> = { above: 'rises above', below: 'falls below' };

	type Props = {
		automations: SavedAutomation[];
		scenes: SavedScene[];
		devices: Device[];
		connected: boolean;
		onerror: (message: string) => void;
	};
	let { automations, scenes, devices, connected, onerror }: Props = $props();

	let buttons = $derived(devices.filter((device) => device.kind === 'button'));
	let sensors = $derived(
		devices.filter((device): device is Sensor => device.kind === 'contact' || device.kind === 'motion')
	);
	let levels = $derived(
		devices.flatMap((device) => measuredBy(device).map((measure) => ({ device, measure })))
	);
	let lights = $derived(devices.filter((device) => device.kind === 'light' || device.kind === 'plug'));

	const taking = (type: Command['type']) =>
		devices.filter(
			(device) => TAKES[type].includes(device.kind) && (type !== 'set_color_temperature' || hasWhiteTones(device))
		);
	let possible = $derived(
		COMMAND_TYPES.filter(
			(type) => (TAKES[type].includes('light') && type !== 'set_color_temperature') || taking(type).length
		)
	);

	type Only = { between: boolean; light: boolean; sensor: boolean; level: boolean; days: boolean };
	type TriggerDraft = {
		type: Exclude<Trigger['type'], 'lasting'>;
		button?: string;
		which?: string;
		sensed?: string;
		minutes: number | null;
		measured?: string;
		crossing: Crossing;
		threshold: number | null;
		press: Press;
		at: string;
		event: SunEvent;
		offsetMinutes: number | null;
	};
	type Editing = { id?: number; automation?: Automation; only: Only; triggers: TriggerDraft[] };
	let editing = $state<Editing>();
	let command = $state() as Command['type'];

	function nameOf(id: string) {
		return devices.find((device) => device.id === id)?.name ?? id;
	}

	function when(trigger: Trigger) {
		if (trigger.type === 'press') {
			const pressed = trigger.button ? `${trigger.button} of ` : '';
			return `when ${pressed}${nameOf(trigger.device)} gets a ${trigger.press} press`;
		}
		if (trigger.type === 'sensor') return `when ${nameOf(trigger.device)} ${HAPPENS[trigger.reading]}`;
		if (trigger.type === 'lasting') {
			const unit = trigger.minutes === 1 ? 'minute' : 'minutes';
			return `when ${nameOf(trigger.device)} ${LASTS[trigger.reading]} for ${trigger.minutes} ${unit}`;
		}
		if (trigger.type === 'level') {
			const threshold = withUnit(trigger.measure, trigger.threshold);
			return `when ${nameOf(trigger.device)} ${trigger.measure} ${CROSSES[trigger.crossing]} ${threshold}`;
		}
		if (trigger.type === 'time') return `at ${trigger.at}`;
		const minutes = trigger.offsetMinutes;
		const offset = minutes < 0 ? `${-minutes} minutes before ` : minutes > 0 ? `${minutes} minutes after ` : 'at ';
		return `${offset}${trigger.event}`;
	}

	function only(condition: Condition) {
		if (condition.type === 'between') return `only between ${condition.from} and ${condition.to}`;
		if (condition.type === 'light') return `only if ${nameOf(condition.device)} is ${condition.on ? 'on' : 'off'}`;
		if (condition.type === 'sensor') return `only if ${nameOf(condition.device)} ${EXPECTED[condition.reading]}`;
		if (condition.type === 'level') {
			const threshold = withUnit(condition.measure, condition.threshold);
			return `only if ${nameOf(condition.device)} ${condition.measure} is ${condition.side} ${threshold}`;
		}
		return `only on ${condition.days.map(capitalized).join(' and ')}`;
	}

	function describe({ triggers, action, conditions }: Automation) {
		const chosen = action.devices.map(nameOf).join(' and ');
		const steps = action.devices.length ? [ordered(action.command, chosen)] : [];
		const scene = scenes.find(({ id }) => id === action.scene);
		if (scene) steps.push(`apply ${scene.name}`);
		if (action.alert) steps.push(`send “${action.alert}”`);
		const then = steps.join(' and ');
		return capitalized([triggers.map(when).join(' or '), then, ...conditions.map(only)].join(', '));
	}

	function conditionOf<T extends Condition['type']>(automation: Automation | undefined, type: T) {
		return automation?.conditions.find(
			(condition): condition is Extract<Condition, { type: T }> => condition.type === type
		);
	}

	function edit(next: { id?: number; automation?: Automation }) {
		const has = (type: Condition['type']) => conditionOf(next.automation, type) !== undefined;
		editing = {
			...next,
			only: {
				between: has('between'),
				light: has('light'),
				sensor: has('sensor'),
				level: has('level'),
				days: has('days')
			},
			triggers: next.automation?.triggers.map(draftOf) ?? [draftOf()]
		};
		command = next.automation?.action.command.type ?? 'turn_on';
	}

	function draftOf(trigger?: Trigger): TriggerDraft {
		const draft: TriggerDraft = {
			type: 'press',
			press: 'short',
			minutes: 0,
			crossing: 'above',
			threshold: null,
			at: '',
			event: 'sunrise',
			offsetMinutes: 0
		};
		if (trigger?.type === 'press') {
			return { ...draft, button: trigger.device, which: trigger.button, press: trigger.press };
		}
		if (trigger?.type === 'sensor' || trigger?.type === 'lasting') {
			const minutes = trigger.type === 'lasting' ? trigger.minutes : draft.minutes;
			return { ...draft, type: 'sensor', sensed: sensedValue(trigger.reading, trigger.device), minutes };
		}
		if (trigger?.type === 'level') {
			const { type, device, measure, crossing, threshold } = trigger;
			return { ...draft, type, measured: measuredValue(measure, device), crossing, threshold };
		}
		return { ...draft, ...trigger };
	}

	function buttonsOf(id?: string) {
		return buttons.find((button) => button.id === id)?.buttons;
	}

	/** A switch with several buttons tells no double press. */
	function chooseButton(draft: TriggerDraft, id: string) {
		const several = buttonsOf(id);
		draft.button = id;
		draft.which = several?.[0];
		if (several && draft.press === 'double') draft.press = 'short';
	}

	function sensedValue(reading: Reading, device: string) {
		return JSON.stringify({ device, reading });
	}

	function measuredValue(measure: Measure, device: string) {
		return JSON.stringify({ device, measure });
	}

	function triggerFrom(draft: TriggerDraft): Trigger {
		const { type, button, which, sensed, minutes, measured, crossing, threshold, press, at, event, offsetMinutes } =
			draft;
		if (type === 'time') return { type, at };
		if (type === 'sun') return { type, event, offsetMinutes: Number(offsetMinutes) };
		if (type === 'sensor' && minutes) return { type: 'lasting', ...JSON.parse(sensed!), minutes };
		if (type === 'sensor') return { type, ...JSON.parse(sensed!) };
		if (type === 'level') return { type, ...JSON.parse(measured!), crossing, threshold };
		return { type, device: button!, button: which, press };
	}

	function percentOf(type: Command['type'], initial?: Command) {
		return initial?.type === type && 'percent' in initial ? initial.percent : 100;
	}

	function targetOf(initial?: Command) {
		return initial?.type === 'set_target' ? initial.target : 20;
	}

	function kelvinOf(initial?: Command) {
		return initial?.type === 'set_color_temperature' ? initial.kelvin : WARM_WHITE;
	}

	function automationFrom(form: HTMLFormElement): Automation {
		const fields = new FormData(form);
		const field = (name: string) => String(fields.get(name));
		const { only, triggers } = editing!;
		const conditions: Condition[] = [];
		if (only.between) conditions.push({ type: 'between', from: field('from'), to: field('to') });
		if (only.light) conditions.push({ type: 'light', device: field('checked-light'), on: field('state') === 'on' });
		if (only.sensor) conditions.push({ type: 'sensor', ...JSON.parse(field('expected-report')) });
		if (only.level) {
			const side = field('side') as Crossing;
			conditions.push({
				type: 'level',
				...JSON.parse(field('checked-level')),
				side,
				threshold: Number(field('limit'))
			});
		}
		if (only.days) conditions.push({ type: 'days', days: fields.getAll('day') as Weekday[] });
		return {
			name: field('name'),
			triggers: triggers.map(triggerFrom),
			action: {
				devices: fields.getAll('device') as string[],
				command: commandOf(command, Number(field('percent')), Number(field('target')), Number(field('kelvin'))),
				alert: field('alert') || undefined,
				scene: Number(fields.get('scene')) || undefined
			},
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
		{@const between = conditionOf(editing.automation, 'between')}
		{@const checkedLight = conditionOf(editing.automation, 'light')}
		{@const expected = conditionOf(editing.automation, 'sensor')}
		{@const checkedLevel = conditionOf(editing.automation, 'level')}
		{@const days = conditionOf(editing.automation, 'days')}
		<form onsubmit={save}>
			<label for="automation-name">Name</label>
			<input id="automation-name" type="text" name="name" value={editing.automation?.name} />
			{#each editing.triggers as trigger, index (trigger)}
				{@const id = `trigger-${index}`}
				<div class="trigger" role="group" aria-label="Trigger {index + 1}">
					<label for="{id}-type">Trigger</label>
					<div class="trigger-type">
						<select id="{id}-type" bind:value={trigger.type}>
							<option value="press">A button press</option>
							{#if sensors.length}
								<option value="sensor">A sensor</option>
							{/if}
							{#if levels.length}
								<option value="level">A level</option>
							{/if}
							<option value="time">A time of day</option>
							<option value="sun">Sunrise or sunset</option>
						</select>
						{#if editing.triggers.length > 1}
							<button
								type="button"
								class="small quiet"
								aria-label="Remove trigger {index + 1}"
								onclick={() => editing!.triggers.splice(index, 1)}
							>
								Remove
							</button>
						{/if}
					</div>
					{#if trigger.type === 'time'}
						<label for="{id}-time">Time</label>
						<input id="{id}-time" type="time" bind:value={trigger.at} />
					{:else if trigger.type === 'sensor'}
						<label for="{id}-sensor">Sensor</label>
						<select id="{id}-sensor" bind:value={trigger.sensed}>
							{#each sensors as sensor (sensor.id)}
								{#each READINGS[sensor.kind] as reading (reading)}
									<option value={sensedValue(reading, sensor.id)}>{sensor.name} {HAPPENS[reading]}</option>
								{/each}
							{/each}
						</select>
						<label for="{id}-minutes">For minutes (0: at once)</label>
						<input id="{id}-minutes" type="number" min="0" max="1440" bind:value={trigger.minutes} />
					{:else if trigger.type === 'level'}
						<label for="{id}-level">Level</label>
						<select id="{id}-level" bind:value={trigger.measured}>
							{#each levels as { device, measure } (measuredValue(measure, device.id))}
								<option value={measuredValue(measure, device.id)}>{device.name} {measure}</option>
							{/each}
						</select>
						<label for="{id}-crossing">Crossing</label>
						<select id="{id}-crossing" bind:value={trigger.crossing}>
							<option value="above">Rises above</option>
							<option value="below">Falls below</option>
						</select>
						<label for="{id}-threshold">Threshold</label>
						<input id="{id}-threshold" type="number" step="0.1" required bind:value={trigger.threshold} />
					{:else if trigger.type === 'sun'}
						<label for="{id}-sun">Sun</label>
						<select id="{id}-sun" bind:value={trigger.event}>
							<option value="sunrise">Sunrise</option>
							<option value="sunset">Sunset</option>
						</select>
						<label for="{id}-offset">Minutes after (negative: before)</label>
						<input id="{id}-offset" type="number" min="-720" max="720" bind:value={trigger.offsetMinutes} />
					{:else}
						{@const several = buttonsOf(trigger.button)}
						<label for="{id}-button">Button</label>
						<select id="{id}-button" bind:value={() => trigger.button, (chosen) => chooseButton(trigger, chosen!)}>
							{#each buttons as button (button.id)}
								<option value={button.id}>{button.name}</option>
							{/each}
						</select>
						{#if several}
							<label for="{id}-which">Which button</label>
							<select id="{id}-which" bind:value={trigger.which}>
								{#each several as which (which)}
									<option value={which}>{which}</option>
								{/each}
							</select>
						{/if}
						<label for="{id}-press">Press</label>
						<select id="{id}-press" bind:value={trigger.press}>
							<option value="short">Short press</option>
							{#if !several}
								<option value="double">Double press</option>
							{/if}
							<option value="long">Long press</option>
						</select>
					{/if}
				</div>
			{/each}
			<button type="button" class="small another" onclick={() => editing!.triggers.push(draftOf())}>
				Add another trigger
			</button>
			<label for="automation-command">Command</label>
			<select id="automation-command" bind:value={command}>
				{#each possible as type (type)}
					<option value={type}>{COMMANDS[type]}</option>
				{/each}
			</select>
			<fieldset class="choices">
				<legend>Devices</legend>
				{#each taking(command) as device (device.id)}
					<label>
						<input
							type="checkbox"
							name="device"
							value={device.id}
							checked={editing.automation?.action.devices.includes(device.id)}
						/>
						{device.name}
					</label>
				{/each}
			</fieldset>
			{#if command === 'set_brightness' || command === 'set_position'}
				<label for="automation-percent">{command === 'set_brightness' ? 'Brightness' : 'Position'}</label>
				<input
					id="automation-percent"
					type="number"
					name="percent"
					min={command === 'set_brightness' ? 1 : 0}
					max="100"
					value={percentOf(command, editing.automation?.action.command)}
				/>
			{:else if command === 'set_target'}
				<label for="automation-target">Temperature</label>
				<input
					id="automation-target"
					type="number"
					name="target"
					min={LOWEST}
					max={HIGHEST}
					step="0.5"
					value={targetOf(editing.automation?.action.command)}
				/>
			{:else if command === 'set_color_temperature'}
				<label for="automation-kelvin">Color temperature</label>
				<input
					id="automation-kelvin"
					type="number"
					name="kelvin"
					min="1000"
					max="10000"
					step="100"
					value={kelvinOf(editing.automation?.action.command)}
				/>
			{/if}
			{#if scenes.length}
				<label for="automation-scene">Scene (optional)</label>
				<select id="automation-scene" name="scene" value={editing.automation?.action.scene}>
					<option value="">None</option>
					{#each scenes as scene (scene.id)}
						<option value={scene.id}>{scene.name}</option>
					{/each}
				</select>
			{/if}
			<label for="automation-alert">Alert on the phones (optional)</label>
			<input
				id="automation-alert"
				type="text"
				name="alert"
				maxlength="200"
				value={editing.automation?.action.alert}
			/>
			<label class="condition"><input type="checkbox" bind:checked={editing.only.between} /> Only between</label>
			{#if editing.only.between}
				<label for="condition-from">From</label>
				<input id="condition-from" type="time" name="from" value={between?.from} />
				<label for="condition-to">To</label>
				<input id="condition-to" type="time" name="to" value={between?.to} />
			{/if}
			<label class="condition"><input type="checkbox" bind:checked={editing.only.light} /> Only if a light or plug is</label>
			{#if editing.only.light}
				<label for="condition-light">Checked light or plug</label>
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
			{#if sensors.length}
				<label class="condition">
					<input type="checkbox" bind:checked={editing.only.sensor} /> Only if a sensor reports
				</label>
			{/if}
			{#if editing.only.sensor}
				<label for="condition-sensor">Expected report</label>
				<select
					id="condition-sensor"
					name="expected-report"
					value={expected && sensedValue(expected.reading, expected.device)}
				>
					{#each sensors as sensor (sensor.id)}
						{#each READINGS[sensor.kind] as reading (reading)}
							<option value={sensedValue(reading, sensor.id)}>{sensor.name} {EXPECTED[reading]}</option>
						{/each}
					{/each}
				</select>
			{/if}
			{#if levels.length}
				<label class="condition">
					<input type="checkbox" bind:checked={editing.only.level} /> Only if a level is
				</label>
			{/if}
			{#if editing.only.level}
				<label for="condition-level">Checked level</label>
				<select
					id="condition-level"
					name="checked-level"
					value={checkedLevel && measuredValue(checkedLevel.measure, checkedLevel.device)}
				>
					{#each levels as { device, measure } (measuredValue(measure, device.id))}
						<option value={measuredValue(measure, device.id)}>{device.name} {measure}</option>
					{/each}
				</select>
				<label for="condition-side">Side</label>
				<select id="condition-side" name="side" value={checkedLevel?.side ?? 'above'}>
					<option value="above">Above</option>
					<option value="below">Below</option>
				</select>
				<label for="condition-limit">Limit</label>
				<input
					id="condition-limit"
					type="number"
					step="0.1"
					required
					name="limit"
					value={checkedLevel?.threshold}
				/>
			{/if}
			<label class="condition"><input type="checkbox" bind:checked={editing.only.days} /> Only on</label>
			{#if editing.only.days}
				<fieldset class="choices">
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
		grid-template-columns: fit-content(45%) minmax(0, 1fr);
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
	.trigger {
		grid-column: 1 / -1;
		display: grid;
		grid-template-columns: subgrid;
		gap: inherit;
		align-items: center;
		padding-bottom: 0.625rem;
		border-bottom: 1px solid var(--line);
	}
	.trigger-type {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem;
	}
	.trigger-type select {
		flex: 1 10rem;
		min-width: 0;
	}
	.another {
		grid-column: 1 / -1;
		justify-self: start;
	}
	.condition {
		grid-column: 1 / -1;
		display: flex;
		align-items: center;
		gap: 0.5rem;
		margin-top: 0.25rem;
		color: var(--text);
	}
	.choices {
		grid-column: 1 / -1;
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 1rem;
		margin: 0;
	}
	.choices label {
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
