<script lang="ts">
	import type { TimedPhoneme } from '#lib/backend/requests.ts';

	interface Props {
		phonemes: TimedPhoneme[];
		startTime: number;
		endTime: number;
		time: number;
	}

	let { phonemes, startTime, endTime, time }: Props = $props();

	const HEARD_FOR_SECONDS = 0.06;

	function acrossLane(moment: number): string {
		return `${((moment - startTime) / (endTime - startTime)) * 100}%`;
	}
</script>

<div class="lane" aria-label="Phonemes heard in the audio">
	{#each phonemes as { phoneme, time: heardAt }, index (index)}
		<span
			class={['phoneme', { sounding: Math.abs(time - heardAt) < HEARD_FOR_SECONDS }]}
			style:left={acrossLane(heardAt)}
		>
			{phoneme}
		</span>
	{/each}
</div>

<style>
	.lane {
		position: relative;
		height: 1.4rem;
		font-size: 0.8rem;
		color: var(--text-muted);
	}

	.phoneme {
		position: absolute;
		transform: translateX(-50%);
		white-space: nowrap;
	}

	.sounding {
		color: var(--accent);
		font-weight: 600;
	}
</style>
