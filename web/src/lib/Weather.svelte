<script lang="ts">
	import { loadWeather, type Place, type Weather } from './api';
	import { degrees, hoursLeft, scaleOf, shortDay, skyIcon, skyName } from './forecast';
	import TemperatureChart from './TemperatureChart.svelte';

	let { place }: { place: Place | null } = $props();

	const REFRESH_MS = 15 * 60_000;

	let weather = $state<Weather>();
	let unknown = $state('');

	let where = $derived(place && `${place.latitude}, ${place.longitude}`);

	async function load() {
		try {
			weather = await loadWeather();
			unknown = '';
		} catch (reason) {
			unknown = (reason as Error).message;
		}
	}

	/** Every update of the home makes a new `place`, but only another place has another weather. */
	$effect(() => {
		void where;
		load();
		const refresh = setInterval(load, REFRESH_MS);
		return () => clearInterval(refresh);
	});

	function chance(rain: number | null) {
		return rain === null ? '' : `💧 ${rain}%`;
	}
</script>

{#snippet fact(name: string, value: string)}
	<div><dt>{name}</dt><dd>{value}</dd></div>
{/snippet}

{#if unknown}
	<p class="notice" role="status">{unknown}</p>
{/if}
{#if weather}
	{@const scale = scaleOf(weather.days.flatMap(({ lowest, highest }) => [lowest, highest]))}
	<section class="panel" aria-labelledby="outside-title">
		<h2 id="outside-title">Outside now</h2>
		<div class="now">
			<span class="icon" aria-hidden="true">{skyIcon(weather.sky, weather.isDay)}</span>
			<strong>{weather.temperature} °C</strong>
			<span>{skyName(weather.sky)}</span>
		</div>
		<dl>
			{@render fact('Feels like', `${weather.feelsLike} °C`)}
			{@render fact('Humidity', `${weather.humidity}%`)}
			{@render fact('Wind', `${Math.round(weather.wind)} km/h`)}
			{@render fact('Gusts', `${Math.round(weather.gusts)} km/h`)}
		</dl>
	</section>

	<section class="panel" aria-label="Temperature this week">
		<TemperatureChart days={weather.days} now={weather} />
	</section>

	<section class="panel" aria-labelledby="week-title">
		<h2 id="week-title">The week ahead</h2>
		<div>
			{#each weather.days as day, index (day.date)}
				{@const today = index === 0}
				<details name="day" open={today}>
					<summary>
						<span class="day">{today ? 'Today' : shortDay(day.date)}</span>
						<span class="sky"><span aria-hidden="true">{skyIcon(day.sky)}</span> <span>{skyName(day.sky)}</span></span>
						<span class="chance">{chance(day.rainChance)}</span>
						<span class="low">{degrees(day.lowest)}</span>
						<span class="range" aria-hidden="true">
							<span style:left="{scale.percent(day.lowest)}%" style:right="{100 - scale.percent(day.highest)}%"></span>
						</span>
						<span class="high">{degrees(day.highest)}</span>
					</summary>
					<dl>
						{@render fact('Rain', `${day.rain} mm`)}
						{@render fact('Wind', `up to ${Math.round(day.wind)} km/h`)}
						{@render fact('Gusts', `up to ${Math.round(day.gusts)} km/h`)}
						{#if day.uv !== null}
							{@render fact('UV index', String(Math.round(day.uv)))}
						{/if}
						{@render fact('Sunrise', day.sunrise)}
						{@render fact('Sunset', day.sunset)}
					</dl>
					<!-- svelte-ignore a11y_no_noninteractive_tabindex: it scrolls, so the keyboard has to reach it. -->
					<div class="hours" role="region" aria-label="{shortDay(day.date)}, hour by hour" tabindex="0">
						<ol>
							{#each today ? hoursLeft(day.hours, weather.at) : day.hours as hour, position (position)}
								<li>
									<span class="muted">{hour.at}</span>
									<span class="icon" role="img" aria-label={skyName(hour.sky)}>{skyIcon(hour.sky, hour.isDay)}</span>
									<strong>{degrees(hour.temperature)}</strong>
									<span class="chance">{chance(hour.rainChance)}</span>
									<span class="muted">{hour.rain} mm</span>
									<span class="muted">{Math.round(hour.wind)} km/h</span>
								</li>
							{/each}
						</ol>
					</div>
				</details>
			{/each}
		</div>
		<p class="source muted">Weather data by <a href="https://open-meteo.com/">Open-Meteo.com</a></p>
	</section>
{:else if !unknown}
	<p class="muted">Loading the weather…</p>
{/if}

<style>
	section {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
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
	details {
		border-top: 1px solid var(--line);
	}
	details:first-child {
		border-top: 0;
	}
	details[open] {
		padding-bottom: 1rem;
	}
	summary {
		display: grid;
		grid-template-columns: 4.5rem minmax(0, 1fr) 4.5rem 2.5rem minmax(4rem, 1fr) 2.5rem;
		align-items: center;
		gap: 0.75rem;
		padding: 0.75rem 0;
		cursor: pointer;
		list-style: none;
		font-variant-numeric: tabular-nums;
	}
	summary::-webkit-details-marker {
		display: none;
	}
	summary:hover .day {
		text-decoration: underline;
	}
	.day,
	.high {
		font-weight: 600;
	}
	.low {
		color: var(--muted);
		text-align: right;
	}
	.chance {
		color: var(--muted);
		font-size: 0.875rem;
		white-space: nowrap;
	}
	.range {
		position: relative;
		height: 0.375rem;
		border-radius: 999px;
		background: var(--surface-sunk);
	}
	.range span {
		position: absolute;
		inset-block: 0;
		border-radius: 999px;
		background: var(--accent);
	}
	.hours {
		margin-top: 1rem;
		overflow-x: auto;
		border-radius: var(--radius-small);
		background: var(--surface-sunk);
	}
	ol {
		display: flex;
		width: max-content;
		margin: 0;
		padding: 0.75rem 0.5rem;
		list-style: none;
	}
	li {
		display: grid;
		justify-items: center;
		gap: 0.25rem;
		min-width: 4.25rem;
		font-size: 0.8125rem;
		font-variant-numeric: tabular-nums;
	}
	li .icon {
		font-size: 1.375rem;
		line-height: 1.2;
	}
	li strong {
		font-size: 1rem;
	}
	.source {
		margin: 0;
		font-size: 0.8125rem;
	}
	.source a {
		color: inherit;
	}
	@media (max-width: 36rem) {
		summary {
			grid-template-columns: 3.5rem 1.5rem 3.5rem 2rem minmax(0, 1fr) 2rem;
			gap: 0.5rem;
		}
		.sky span + span {
			position: absolute;
			width: 1px;
			height: 1px;
			overflow: hidden;
			clip-path: inset(50%);
		}
	}
</style>
