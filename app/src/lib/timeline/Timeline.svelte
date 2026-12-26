<script lang="ts">
	import type { Curve } from '#lib/backend/requests.ts';
	import type { Line } from '#lib/line/line.ts';
	import PhonemeLane from '#lib/line/PhonemeLane.svelte';
	import type { SpeechAudio } from '#lib/line/speech_audio.ts';
	import CurveLane from './CurveLane.svelte';
	import WaveformLane from './WaveformLane.svelte';

	interface Props {
		line: Line;
		audio: SpeechAudio | null;
		time: number;
		onscrub: (time: number) => void;
	}

	let { line, audio, time, onscrub }: Props = $props();

	const MOUTH_CURVES = ['open', 'wide', 'W', 'PBM', 'FV', 'ShCh', 'tBack', 'tRoof', 'tTeeth'];

	const curveGroups = $derived.by(() => {
		const moveTheMouth = (curve: Curve) => MOUTH_CURVES.includes(curve.name);
		return [
			{ title: 'Mouth', curves: line.curves.filter(moveTheMouth) },
			{ title: 'Face and head', curves: line.curves.filter((curve) => !moveTheMouth(curve)) }
		].filter((group) => group.curves.length > 0);
	});

	const playheadAcross = $derived(
		`${((time - line.startTime) / (line.endTime - line.startTime)) * 100}%`
	);

	let tracks: HTMLElement;

	function scrub(event: PointerEvent) {
		if (event.buttons !== 1) return;
		const { left, width } = tracks.getBoundingClientRect();
		const across = Math.min(Math.max((event.clientX - left) / width, 0), 1);
		onscrub(line.startTime + across * (line.endTime - line.startTime));
	}
</script>

<div class="timeline" onpointerdown={scrub} onpointermove={scrub} role="presentation">
	<div class="tracks" bind:this={tracks}>
		<div class="playhead" style:left={playheadAcross}></div>
	</div>

	{#if audio}
		<span class="name">Audio</span>
		<WaveformLane {audio} startTime={line.startTime} endTime={line.endTime} />
	{/if}
	{#if line.phonemes.length > 0}
		<span class="name">Phonemes</span>
		<PhonemeLane
			phonemes={line.phonemes}
			startTime={line.startTime}
			endTime={line.endTime}
			{time}
		/>
	{/if}
	{#each curveGroups as { title, curves } (title)}
		<h2>{title}</h2>
		{#each curves as curve (curve.name)}
			<span class="name">{curve.name}</span>
			<CurveLane {curve} startTime={line.startTime} endTime={line.endTime} />
		{/each}
	{/each}
</div>

<style>
	.timeline {
		position: relative;
		display: grid;
		grid-template-columns: 9rem 1fr;
		align-items: center;
		row-gap: 2px;
		padding: 0.4rem 0.9rem;
		cursor: ew-resize;
		user-select: none;
		touch-action: none;
	}

	.tracks {
		position: absolute;
		inset: 0 0.9rem 0 9.9rem;
		pointer-events: none;
	}

	.playhead {
		position: absolute;
		top: 0;
		bottom: 0;
		width: 1px;
		background: var(--text);
	}

	.name {
		overflow: hidden;
		font-size: 0.8rem;
		color: var(--text-muted);
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	h2 {
		grid-column: 1 / -1;
		margin: 0.5rem 0 0.1rem;
		font-size: 0.75rem;
		font-weight: 600;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		color: var(--text-muted);
	}
</style>
