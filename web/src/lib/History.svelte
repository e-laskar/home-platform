<script lang="ts">
	import { HISTORY_PAGE, loadHistory, type Device, type HistoryEntry, type Home } from './api';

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

	function told({ device: id, change, cause }: HistoryEntry) {
		const what =
			change.type === 'press'
				? `got ${PRESSES[change.press]}`
				: !change.on
					? 'turned off'
					: change.brightness === null
						? 'turned on'
						: `turned on at ${change.brightness}%`;
		const why =
			cause.type === 'automation'
				? `by the automation ${cause.name}`
				: cause.type === 'device'
					? 'at the device'
					: 'from the dashboard';
		return `${nameOf(id, home.devices)} ${what} ${why}`;
	}

	function shown(at: number) {
		return new Date(at).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'medium' });
	}
</script>

<section aria-labelledby="history-title">
	<h2 id="history-title">History</h2>
	<label for="history-device">Device</label>
	<select id="history-device" bind:value={device}>
		<option value="">All devices</option>
		{#each home.devices as known (known.id)}
			<option value={known.id}>{known.name}</option>
		{/each}
	</select>
	<ol>
		{#each entries as entry (entry.id)}
			<li>
				<time datetime={new Date(entry.at).toISOString()}>{shown(entry.at)}</time>
				<span>{told(entry)}</span>
			</li>
		{:else}
			<p>Nothing has happened yet.</p>
		{/each}
	</ol>
	{#if more}
		<button type="button" onclick={() => load(true)}>Show more</button>
	{/if}
</section>

<style>
	ol {
		list-style: none;
		padding: 0;
	}
	li {
		display: flex;
		flex-wrap: wrap;
		gap: 0 0.75rem;
		padding: 0.25rem 0;
	}
	time {
		color: GrayText;
		font-variant-numeric: tabular-nums;
	}
</style>
