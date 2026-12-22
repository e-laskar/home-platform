<script lang="ts">
	import { setPlace, type Place } from './api';

	type Props = {
		place: Place | null;
		connected: boolean;
		onerror: (message: string) => void;
	};
	let { place, connected, onerror }: Props = $props();

	const browserTimeZone = Intl.DateTimeFormat().resolvedOptions().timeZone;

	async function save(event: SubmitEvent & { currentTarget: HTMLFormElement }) {
		event.preventDefault();
		onerror('');
		const fields = new FormData(event.currentTarget);
		try {
			await setPlace({
				latitude: Number(fields.get('latitude')),
				longitude: Number(fields.get('longitude')),
				timeZone: String(fields.get('timeZone'))
			});
		} catch (reason) {
			onerror((reason as Error).message);
		}
	}
</script>

<section class="panel" aria-labelledby="place-title">
	<h2 id="place-title">Location</h2>
	<p class="muted">
		{place ? `${place.latitude}, ${place.longitude} in ${place.timeZone}` : 'Not set yet: sunrise and sunset need it.'}
	</p>
	<form onsubmit={save}>
		<label for="place-latitude">Latitude</label>
		<input id="place-latitude" type="number" name="latitude" step="any" min="-90" max="90" required value={place?.latitude} />
		<label for="place-longitude">Longitude</label>
		<input
			id="place-longitude"
			type="number"
			name="longitude"
			step="any"
			min="-180"
			max="180"
			required
			value={place?.longitude}
		/>
		<label for="place-time-zone">Time zone</label>
		<input id="place-time-zone" type="text" name="timeZone" required value={place?.timeZone ?? browserTimeZone} />
		<div class="form-buttons">
			<button type="submit" disabled={!connected}>Save location</button>
		</div>
	</form>
</section>

<style>
	section {
		display: flex;
		flex-direction: column;
		gap: 1rem;
	}
	p {
		margin: 0;
		font-size: 0.9375rem;
	}
	form {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 0.625rem 1rem;
		align-items: center;
	}
	.form-buttons {
		grid-column: 1 / -1;
		margin-top: 0.25rem;
	}
</style>
