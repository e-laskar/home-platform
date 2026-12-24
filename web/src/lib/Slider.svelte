<script lang="ts" module>
	export const SETTLE_MS = 300;
</script>

<script lang="ts">
	import { onDestroy } from 'svelte';

	type Props = {
		value: number;
		min: number;
		max?: number;
		step?: number;
		label: string;
		disabled: boolean;
		/** Styles it as a scale from warm to cool white. */
		warmth?: boolean;
		send: (value: number) => Promise<number>;
	};
	let { value, min, max = 100, step = 1, label, disabled, warmth = false, send }: Props = $props();

	let settling: ReturnType<typeof setTimeout> | undefined;

	async function move(slider: HTMLInputElement, percent: number) {
		slider.value = String(await send(percent));
	}

	function moveOnceSettled(slider: HTMLInputElement) {
		const percent = slider.valueAsNumber;
		clearTimeout(settling);
		settling = setTimeout(() => !disabled && move(slider, percent), SETTLE_MS);
	}

	onDestroy(() => clearTimeout(settling));
</script>

<input
	type="range"
	{min}
	{max}
	{step}
	{value}
	class:warmth
	aria-label={label}
	{disabled}
	onchange={(event) => moveOnceSettled(event.currentTarget)}
/>

<style>
	input {
		width: 100%;
		margin: 0.25rem 0;
	}
	.warmth {
		accent-color: #f5b25c;
		background: linear-gradient(to right, #ffb35c, #fff3e0, #cfe3ff);
		border-radius: 999px;
		height: 0.5rem;
	}
</style>
