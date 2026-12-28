<script lang="ts">
	import { HISTORY_PAGE, loadHistory, type Change, type Device, type HistoryEntry, type Home } from './api';
	import { withUnit } from './levels';

	type Props = {
		home: Home;
		onerror: (message: string) => void;
	};
	let { home, onerror }: Props = $props();

	let device = $state('');
	let entries = $state<HistoryEntry[]>([]);
	let more = $state(false);
	let latest: object | undefined;

	const PRESSES = { short: 'a short press', double: 'a double press', long: 'a long press' };

	const READINGS = {
		open: 'opened',
		closed: 'closed',
		motion: 'detected motion',
		no_motion: 'stopped detecting motion'
	};

	async function load(older: boolean) {
		const mine = {};
		latest = mine;
		const before = older ? entries.at(-1)!.id : undefined;
		try {
			const page = await loadHistory(device, before);
			if (mine !== latest) return;
			entries = older ? [...entries, ...page] : page;
			more = page.length === HISTORY_PAGE;
		} catch (reason) {
			onerror((reason as Error).message);
		}
	}

	$effect(() => {
		void home;
		void device;
		load(false);
	});

	function nameOf(id: string, devices: Device[]) {
		return devices.find((known) => known.id === id)?.name ?? id;
	}

	function what(change: Exclude<Change, { type: 'level' | 'reading' }>) {
		if (change.type === 'press') {
			return `got ${PRESSES[change.press]}${change.button ? ` on ${change.button}` : ''}`;
		}
		if (change.type === 'thermostat') return `set to ${change.target} °C`;
		if (change.type === 'cover') {
			if (!change.open) return 'closed';
			return change.position === null ? 'opened' : `opened at ${change.position}%`;
		}
		if (!change.on) return 'turned off';
		if (change.type === 'plug') return 'turned on';
		const brightness = change.brightness === null ? [] : [`${change.brightness}%`];
		const told = [...brightness, ...(change.kelvin ? [`${change.kelvin} K`] : [])].join(' and ');
		return told ? `turned on at ${told}` : 'turned on';
	}

	function told({ device: id, change, cause }: HistoryEntry) {
		const name = nameOf(id, home.devices);
		if (change.type === 'level') return `${name} ${change.measure} at ${withUnit(change.measure, change.value)}`;
		if (change.type === 'reading') return `${name} ${READINGS[change.reading]}`;
		const why =
			cause.type === 'automation'
				? `by the automation ${cause.name}`
				: cause.type === 'device'
					? 'at the device'
					: 'from the dashboard';
		return `${name} ${what(change)} ${why}`;
	}

	function shown(at: number) {
		return new Date(at).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'medium' });
	}
</script>

<section class="panel" aria-labelledby="history-title">
	<h2 id="history-title">History</h2>
	<div class="filter">
		<label for="history-device">Device</label>
		<select id="history-device" bind:value={device}>
			<option value="">All devices</option>
			{#each home.devices as known (known.id)}
				<option value={known.id}>{known.name}</option>
			{/each}
		</select>
	</div>
	<ol>
		{#each entries as entry (entry.id)}
			<li>
				<time datetime={new Date(entry.at).toISOString()}>{shown(entry.at)}</time>
				<span>{told(entry)}</span>
			</li>
		{:else}
			<p class="muted">Nothing has happened yet.</p>
		{/each}
	</ol>
	{#if more}
		<button type="button" class="more" onclick={() => load(true)}>Show more</button>
	{/if}
</section>

<style>
	section {
		display: flex;
		flex-direction: column;
		gap: 1rem;
	}
	.filter {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		max-width: 24rem;
	}
	ol {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	li {
		display: grid;
		grid-template-columns: 12.5rem 1fr;
		gap: 0.75rem;
		padding: 0.625rem 0;
		border-top: 1px solid var(--line);
	}
	li:first-child {
		border-top: 0;
	}
	time {
		color: var(--muted);
		font-size: 0.875rem;
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	.more {
		align-self: center;
	}
	@media (max-width: 30rem) {
		li {
			grid-template-columns: 1fr;
			gap: 0.125rem;
		}
	}
</style>
