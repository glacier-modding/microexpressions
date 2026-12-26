<script lang="ts">
	import type { Curve } from '#lib/backend/requests.ts';
	import { valueAt, valueRange } from '#lib/line/curve.ts';

	interface Props {
		curve: Curve;
		startTime: number;
		endTime: number;
	}

	let { curve, startTime, endTime }: Props = $props();

	const STEPS = 600;
	const HEADROOM = 0.12;

	const range = $derived(valueRange(curve));
	const height = $derived(Math.max(range.highest - range.lowest, Number.EPSILON));
	const top = $derived(range.highest + height * HEADROOM);
	const tallness = $derived(height * (1 + 2 * HEADROOM));

	const trace = $derived.by(() => {
		const secondsPerStep = (endTime - startTime) / STEPS;
		const points = Array.from({ length: STEPS + 1 }, (_, step) => {
			const time = startTime + step * secondsPerStep;
			return `${time},${top - valueAt(curve, time)}`;
		});
		return `M${points.join('L')}`;
	});

	function across(time: number): string {
		return `${((time - startTime) / (endTime - startTime)) * 100}%`;
	}

	function down(value: number): string {
		return `${((top - value) / tallness) * 100}%`;
	}
</script>

<div class="lane">
	<svg
		viewBox="{startTime} 0 {endTime - startTime} {tallness}"
		preserveAspectRatio="none"
		aria-hidden="true"
	>
		<line class="rest" x1={startTime} x2={endTime} y1={top} y2={top} />
		<path d={trace} />
	</svg>
	{#each curve.keys as key, index (index)}
		<span class="key" style:left={across(key.time)} style:top={down(key.value)}></span>
	{/each}
</div>

<style>
	.lane {
		position: relative;
		height: 2.2rem;
	}

	svg {
		display: block;
		width: 100%;
		height: 100%;
	}

	path {
		fill: none;
		stroke: var(--accent);
		stroke-width: 1.5;
		vector-effect: non-scaling-stroke;
	}

	.rest {
		stroke: var(--border);
		vector-effect: non-scaling-stroke;
	}

	.key {
		position: absolute;
		width: 5px;
		height: 5px;
		margin: -2.5px 0 0 -2.5px;
		border-radius: 50%;
		background: var(--text);
	}
</style>
