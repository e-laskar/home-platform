<script lang="ts" module>
	export const SETTLE_MS = 300;
</script>

<script lang="ts">
	import { onDestroy } from 'svelte';

	type Props = {
		value: number;
		min: number;
		label: string;
		disabled: boolean;
		send: (percent: number) => Promise<number>;
	};
	let { value, min, label, disabled, send }: Props = $props();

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
	max="100"
	{value}
	aria-label={label}
	{disabled}
	onchange={(event) => moveOnceSettled(event.currentTarget)}
/>

<style>
	input {
		width: 100%;
		margin: 0.25rem 0;
	}
</style>
