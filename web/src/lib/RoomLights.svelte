<script lang="ts">
	import { switchRoomLights, type Light } from './api';

	type Props = {
		room: string;
		lights: Light[];
		connected: boolean;
		onerror: (message: string) => void;
	};
	let { room, lights, connected, onerror }: Props = $props();

	let switching = $state(false);
	let lit = $derived(lights.filter((light) => light.on).length);
	let shown = $derived.by(() => {
		if (lit === 0) return 'Lights off';
		return lit === lights.length ? 'Lights on' : `${lit} of ${lights.length} lights on`;
	});

	/** The lights shown here are left alone: only the live feed says what is true. */
	async function turn(on: boolean) {
		onerror('');
		switching = true;
		try {
			await switchRoomLights(room, on);
		} catch (reason) {
			onerror((reason as Error).message);
		}
		switching = false;
	}
</script>

<div aria-busy={switching}>
	<span class="muted">{shown}</span>
	<button aria-label="Turn on the lights of {room}" disabled={!connected || switching} onclick={() => turn(true)}>
		Turn on
	</button>
	<button aria-label="Turn off the lights of {room}" disabled={!connected || switching} onclick={() => turn(false)}>
		Turn off
	</button>
</div>

<style>
	div {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}
	span {
		margin-right: 0.25rem;
		font-size: 0.9375rem;
	}
	button {
		min-height: 2rem;
		padding: 0.25rem 0.75rem;
		font-size: 0.875rem;
	}
</style>
