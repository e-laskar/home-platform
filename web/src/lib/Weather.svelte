<script lang="ts">
	import { loadWeather, type Home, type Sky, type Weather } from './api';
	import { withUnit } from './levels';

	let { home }: { home: Home } = $props();

	const REFRESH_MS = 15 * 60_000;
	const SKIES: Record<Sky, { icon: string; name: string }> = {
		clear: { icon: '☀️', name: 'Clear sky' },
		partly_cloudy: { icon: '⛅', name: 'Partly cloudy' },
		cloudy: { icon: '☁️', name: 'Cloudy' },
		fog: { icon: '🌫️', name: 'Fog' },
		rain: { icon: '🌧️', name: 'Rain' },
		snow: { icon: '🌨️', name: 'Snow' },
		storm: { icon: '⛈️', name: 'Thunderstorm' }
	};

	let weather = $state<Weather>();
	let unknown = $state('');

	let place = $derived(home.place && `${home.place.latitude}, ${home.place.longitude}`);
	let measuring = $derived(
		home.devices
			.map(({ id, name, room, levels }) => ({ id, name, room, ...levels }))
			.filter(({ temperature, humidity }) => temperature !== undefined || humidity !== undefined)
	);

	async function load() {
		try {
			weather = await loadWeather();
			unknown = '';
		} catch (reason) {
			unknown = (reason as Error).message;
		}
	}

	/** Every update of the home makes a new `home`, but only another place has another weather. */
	$effect(() => {
		void place;
		load();
		const refresh = setInterval(load, REFRESH_MS);
		return () => clearInterval(refresh);
	});

	function degrees(temperature: number) {
		return `${Math.round(temperature)}°`;
	}

	/** A date alone is midnight in UTC, whatever the time zone of the browser. */
	function dayOf(date: string) {
		return new Date(date).toLocaleDateString('en', { weekday: 'long', timeZone: 'UTC' });
	}

	function reported(value: number | null, unit: string) {
		return value === null ? 'not reported yet' : `${value}${unit}`;
	}
</script>

<div class="weather">
	<section class="panel" aria-labelledby="outside-title">
		<h2 id="outside-title">Outside</h2>
		{#if unknown}
			<p class="notice" role="status">{unknown}</p>
		{/if}
		{#if weather}
			<div class="now">
				<span class="icon" aria-hidden="true">
					{weather.sky === 'clear' && !weather.isDay ? '🌙' : SKIES[weather.sky].icon}
				</span>
				<strong>{withUnit('temperature', weather.temperature)}</strong>
				<span>{SKIES[weather.sky].name}</span>
			</div>
			<dl>
				<div><dt>Feels like</dt><dd>{withUnit('temperature', weather.feelsLike)}</dd></div>
				<div><dt>Humidity</dt><dd>{weather.humidity}%</dd></div>
				<div><dt>Wind</dt><dd>{Math.round(weather.wind)} km/h</dd></div>
			</dl>
			<ul aria-label="Next days">
				{#each weather.days as day (day.date)}
					<li>
						<span class="day">{dayOf(day.date)}</span>
						<span class="sky"><span aria-hidden="true">{SKIES[day.sky].icon}</span> {SKIES[day.sky].name}</span>
						<span class="rain muted">{day.rain === null ? '' : `${day.rain}% rain`}</span>
						<span class="range">{degrees(day.lowest)} to {degrees(day.highest)}</span>
					</li>
				{/each}
			</ul>
			<p class="source muted">Weather data by <a href="https://open-meteo.com/">Open-Meteo.com</a></p>
		{:else if !unknown}
			<p class="muted">Loading the weather…</p>
		{/if}
	</section>

	<section class="panel" aria-labelledby="inside-title">
		<h2 id="inside-title">Inside</h2>
		<ul>
			{#each measuring as { id, name, room, temperature, humidity } (id)}
				<li>
					<span class="day">{name}<span class="muted">{room ? ` · ${room}` : ''}</span></span>
					{#if temperature !== undefined}
						<span class="range">{reported(temperature, ' °C')}</span>
					{/if}
					{#if humidity !== undefined}
						<span class="muted">{reported(humidity, '%')} humidity</span>
					{/if}
				</li>
			{:else}
				<li class="muted">No device measures the temperature yet.</li>
			{/each}
		</ul>
	</section>
</div>

<style>
	.weather {
		display: grid;
		grid-template-columns: minmax(0, 3fr) minmax(0, 2fr);
		align-items: start;
		gap: 1rem;
	}
	section {
		display: grid;
		gap: 1rem;
	}
	.now {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.25rem 1rem;
	}
	.now .icon {
		font-size: 2.75rem;
		line-height: 1;
	}
	.now strong {
		font-size: 2.5rem;
		line-height: 1.1;
		letter-spacing: -0.02em;
	}
	dl {
		display: flex;
		flex-wrap: wrap;
		gap: 0.75rem 2rem;
		margin: 0;
	}
	dt {
		color: var(--muted);
		font-size: 0.875rem;
	}
	dd {
		margin: 0;
		font-weight: 600;
	}
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	li {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.125rem 1rem;
		padding: 0.625rem 0;
		border-top: 1px solid var(--line);
	}
	li:first-child {
		border-top: 0;
	}
	.day {
		flex: 1 1 7rem;
		font-weight: 600;
	}
	.sky {
		flex: 1 1 8rem;
	}
	.rain {
		min-width: 5rem;
		text-align: right;
	}
	.range {
		min-width: 5rem;
		text-align: right;
		font-variant-numeric: tabular-nums;
		font-weight: 600;
	}
	.source {
		margin: 0;
		font-size: 0.8125rem;
	}
	.source a {
		color: inherit;
	}
	@media (max-width: 48rem) {
		.weather {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
