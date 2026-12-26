<script lang="ts">
	import type { SpeechAudio } from '#lib/line/speech_audio.ts';

	interface Props {
		audio: SpeechAudio;
		startTime: number;
		endTime: number;
	}

	let { audio, startTime, endTime }: Props = $props();

	const STRETCHES = 1200;

	const outline = $derived.by(() => {
		const { lowest, highest } = audio.extremes(STRETCHES);
		const loudest = Math.max(...highest, ...lowest.map(Math.abs), Number.EPSILON);
		const secondsPerStretch = audio.duration / STRETCHES;
		const along = (stretch: number) => (stretch + 0.5) * secondsPerStretch;
		const top = Array.from(highest, (level, stretch) => `${along(stretch)},${-level / loudest}`);
		const bottom = Array.from(lowest, (level, stretch) => `${along(stretch)},${-level / loudest}`);
		return `M${top.join('L')}L${bottom.reverse().join('L')}Z`;
	});
</script>

<svg viewBox="{startTime} -1 {endTime - startTime} 2" preserveAspectRatio="none" aria-hidden="true">
	<path d={outline} />
</svg>

<style>
	svg {
		display: block;
		width: 100%;
		height: 3rem;
	}

	path {
		fill: var(--text-muted);
	}
</style>
