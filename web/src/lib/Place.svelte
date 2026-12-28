<script lang="ts">
	import { setPlace, type Place } from './api';

	type Props = {
		place: Place | null;
		connected: boolean;
		onerror: (message: string) => void;
	};
	let { place, connected, onerror }: Props = $props();

	const browserTimeZone = Intl.DateTimeFormat().resolvedOptions().timeZone;
	/** Finding a position may take a while indoors, and browsers wait forever unless told not to. */
	const LOCATING_MS = 20_000;
	/** By the `code` of a GeolocationPositionError. */
	const NOT_LOCATED: Record<number, string> = {
		1: 'The browser may not share your location: allow it for this site, then try again',
		2: 'The browser could not find your location',
		3: 'The browser took too long to find your location'
	};

	let locating = $state(false);

	async function store(changed: Place) {
		try {
			await setPlace(changed);
		} catch (reason) {
			onerror((reason as Error).message);
		}
	}

	async function save(event: SubmitEvent & { currentTarget: HTMLFormElement }) {
		event.preventDefault();
		onerror('');
		const fields = new FormData(event.currentTarget);
		await store({
			latitude: Number(fields.get('latitude')),
			longitude: Number(fields.get('longitude')),
			timeZone: String(fields.get('timeZone'))
		});
	}

	/** Four decimals are about 10 meters: enough for the sun, and no more than that is kept. */
	function rounded(degrees: number) {
		return Number(degrees.toFixed(4));
	}

	function locate() {
		onerror('');
		if (!window.isSecureContext) {
			onerror('Browsers share your location only over HTTPS: open the home at its https:// address');
			return;
		}
		locating = true;
		navigator.geolocation.getCurrentPosition(
			async ({ coords }) => {
				await store({
					latitude: rounded(coords.latitude),
					longitude: rounded(coords.longitude),
					timeZone: browserTimeZone
				});
				locating = false;
			},
			({ code }) => {
				onerror(NOT_LOCATED[code]);
				locating = false;
			},
			{ timeout: LOCATING_MS }
		);
	}
</script>

<section class="panel" aria-labelledby="place-title">
	<h2 id="place-title">Location</h2>
	<p class="muted">
		{place ? `${place.latitude}, ${place.longitude} in ${place.timeZone}` : 'Not set yet: sunrise and sunset need it.'}
	</p>
	<button type="button" class="locate" aria-busy={locating} disabled={!connected || locating} onclick={locate}>
		<svg viewBox="0 0 24 24" aria-hidden="true">
			<circle cx="12" cy="12" r="6.5" /><circle cx="12" cy="12" r="1.5" /><path d="M12 2v3.5M12 18.5V22M2 12h3.5M18.5 12H22" />
		</svg>
		{locating ? 'Locating…' : 'Use my current location'}
	</button>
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
	.locate {
		align-self: flex-start;
	}
	svg {
		width: 1.125rem;
		height: 1.125rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.75;
		stroke-linecap: round;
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
