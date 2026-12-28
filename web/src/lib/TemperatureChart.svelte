<script lang="ts">
	import type { DayForecast } from './api';
	import { degrees, nearest, pointAt, pointsOf, scaleOf, shortDay, skyIcon, type Point } from './forecast';

	let { days, now }: { days: DayForecast[]; now: { at: string; temperature: number } } = $props();

	let pointed = $state<Point>();

	let points = $derived(pointsOf(days));
	let scale = $derived(scaleOf([now.temperature, ...points.map(({ temperature }) => temperature)]));
	let line = $derived(points.map(({ x, temperature }) => `${x},${100 - scale.percent(temperature)}`).join(' '));
	let current = $derived(pointAt(points, now.at));

	function point(event: PointerEvent & { currentTarget: HTMLElement }) {
		const { left, width } = event.currentTarget.getBoundingClientRect();
		pointed = nearest(points, (event.clientX - left) / width);
	}
</script>

<figure>
	<figcaption id="temperature-title">Temperature this week, hour by hour, in °C</figcaption>
	<div class="chart">
		<div class="scale" aria-hidden="true">
			{#each scale.ticks as tick (tick)}
				<span style:bottom="{scale.percent(tick)}%">{tick}°</span>
			{/each}
		</div>
		<div
			class="plot"
			role="img"
			aria-labelledby="temperature-title"
			onpointermove={point}
			onpointerdown={point}
			onpointerleave={() => (pointed = undefined)}
		>
			{#each scale.ticks as tick (tick)}
				<span class="grid" style:bottom="{scale.percent(tick)}%"></span>
			{/each}
			{#each points.filter(({ at }) => at === '00:00') as { date, x } (date)}
				<span class="midnight" style:left="{x}%"></span>
			{/each}
			<svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
				<polyline points={line} vector-effect="non-scaling-stroke" />
			</svg>
			{#if pointed}
				<span class="crosshair" style:left="{pointed.x}%"></span>
				<span class="dot" style:left="{pointed.x}%" style:bottom="{scale.percent(pointed.temperature)}%"></span>
				<div class="tooltip" role="status" class:before={pointed.x > 50} style:left="{pointed.x}%">
					<strong>{pointed.temperature} °C</strong>
					<span>{shortDay(pointed.date)}, {pointed.at} {skyIcon(pointed.sky, pointed.isDay)}</span>
				</div>
			{:else if current}
				<span class="dot" style:left="{current.x}%" style:bottom="{scale.percent(now.temperature)}%"></span>
				<span class="now" style:left="{current.x}%" style:bottom="{scale.percent(now.temperature)}%">
					Now {degrees(now.temperature)}
				</span>
			{/if}
		</div>
		<div class="days" aria-hidden="true">
			{#each days as { date } (date)}
				<span>{shortDay(date)}</span>
			{/each}
		</div>
	</div>
</figure>

<style>
	figure {
		--series: light-dark(#c9780f, #cf8a2a);
		display: grid;
		gap: 1rem;
		margin: 0;
	}
	figcaption {
		font-weight: 600;
	}
	.chart {
		display: grid;
		grid-template-columns: 2.25rem minmax(0, 1fr);
		row-gap: 0.5rem;
	}
	.scale,
	.plot {
		position: relative;
		height: 11rem;
	}
	.scale,
	.days {
		color: var(--muted);
		font-size: 0.75rem;
		font-variant-numeric: tabular-nums;
	}
	.scale span {
		position: absolute;
		right: 0.5rem;
		transform: translateY(50%);
		line-height: 1;
	}
	.plot {
		cursor: crosshair;
		touch-action: pan-y;
	}
	.plot > * {
		position: absolute;
		pointer-events: none;
	}
	.grid {
		inset-inline: 0;
		border-top: 1px solid var(--line);
	}
	.midnight {
		inset-block: 0;
		border-left: 1px dashed var(--line);
	}
	svg {
		width: 100%;
		height: 100%;
		overflow: visible;
	}
	polyline {
		fill: none;
		stroke: var(--series);
		stroke-width: 2;
		stroke-linejoin: round;
		stroke-linecap: round;
	}
	.crosshair {
		inset-block: 0;
		border-left: 1px solid var(--muted);
	}
	.dot {
		width: 0.5rem;
		height: 0.5rem;
		border: 2px solid var(--surface);
		border-radius: 50%;
		background: var(--series);
		transform: translate(-50%, 50%);
	}
	.now {
		padding: 0 0.25rem;
		border-radius: 0.25rem;
		background: var(--surface);
		font-size: 0.75rem;
		font-weight: 600;
		line-height: 1.3;
		transform: translate(0.5rem, -0.25rem);
		white-space: nowrap;
	}
	.tooltip {
		z-index: 1;
		top: 0;
		display: grid;
		padding: 0.375rem 0.625rem;
		border: 1px solid var(--line);
		border-radius: var(--radius-small);
		background: var(--surface);
		box-shadow: var(--shadow);
		transform: translateX(0.625rem);
		white-space: nowrap;
	}
	.tooltip.before {
		transform: translateX(calc(-100% - 0.625rem));
	}
	.tooltip span {
		color: var(--muted);
		font-size: 0.8125rem;
	}
	.days {
		display: flex;
		grid-column: 2;
	}
	.days span {
		flex: 1;
		text-align: center;
	}
</style>
