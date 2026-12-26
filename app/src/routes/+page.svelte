<script lang="ts">
	import { untrack } from 'svelte';
	import {
		loadAudio,
		loadGameLine,
		loadHead,
		loadPerformance,
		loadSummary,
		type AudioSource,
		type HeadSummary,
		type Take
	} from '#lib/backend/requests.ts';
	import { Head } from '#lib/head/head.ts';
	import HeadView from '#lib/head/HeadView.svelte';
	import { Line } from '#lib/line/line.ts';
	import SaveForGame from '#lib/line/SaveForGame.svelte';
	import { SpeechAudio } from '#lib/line/speech_audio.ts';
	import Timeline from '#lib/timeline/Timeline.svelte';

	let heads = $state<HeadSummary[]>([]);
	let headKey = $state<string>();
	let gameLineToOpen = $state('');
	let audioFileToOpen = $state('');
	let source = $state.raw<AudioSource>();
	let showsGenerated = $state(false);
	let articulation = $state(1);
	let liveliness = $state(1);
	let seed = $state(0);
	let head = $state.raw<Head | null>(null);
	let line = $state.raw<Line | null>(null);
	let speechAudio = $state.raw<SpeechAudio | null>(null);
	let time = $state(0);
	let playing = $state(false);
	let failure = $state<string>();

	const loadedHeads = new Map<string, Promise<Head>>();
	let sourceOnScreen: AudioSource | undefined;

	const isGameLine = $derived(source !== undefined && 'gameLine' in source);
	const isGenerated = $derived(source !== undefined && (!isGameLine || showsGenerated));
	const take = $derived<Take | undefined>(
		source && headKey && isGenerated
			? { audio: source, head: headKey, articulation, liveliness, seed }
			: undefined
	);

	function headNamed(key: string): Promise<Head> {
		let loading = loadedHeads.get(key);
		if (!loading) {
			loading = loadHead(key).then((packet) => new Head(packet));
			loadedHeads.set(key, loading);
		}
		return loading;
	}

	function report(error: unknown) {
		failure = error instanceof Error ? error.message : String(error);
	}

	$effect(() => {
		loadSummary()
			.then((summary) => {
				heads = summary.heads;
				headKey = summary.heads[0]?.key;
			})
			.catch(report);
	});

	$effect(() => {
		const key = headKey;
		const audio = source;
		if (!key) return;

		let lineLoading = null;
		if (take) {
			lineLoading = loadPerformance(take);
		} else if (audio && 'gameLine' in audio) {
			lineLoading = loadGameLine(audio.gameLine, key);
		}

		let superseded = false;
		Promise.all([headNamed(key), lineLoading])
			.then(([loadedHead, linePacket]) => {
				if (superseded) return;
				failure = undefined;
				head = loadedHead;
				line = linePacket && new Line(linePacket);
				if (sourceOnScreen !== audio) {
					sourceOnScreen = audio;
					playing = false;
					time = line?.startTime ?? 0;
				} else if (line) {
					time = Math.min(Math.max(time, line.startTime), line.endTime);
				}
			})
			.catch(report);
		return () => {
			superseded = true;
		};
	});

	$effect(() => {
		const audio = source;
		speechAudio = null;
		if (!audio) return;

		let superseded = false;
		loadAudio(audio)
			.then((packet) => SpeechAudio.decoding(packet))
			.then((decoded) => {
				if (!superseded) speechAudio = decoded;
			})
			.catch(report);
		return () => {
			superseded = true;
		};
	});

	$effect(() => {
		if (!playing || !line) return;

		const { startTime, endTime } = line;
		const voice = speechAudio;
		let playhead = untrack(() => (time >= endTime ? startTime : time));
		let previousTick = performance.now();
		voice?.playFrom(playhead);
		let nextFrame = requestAnimationFrame(function advance(now) {
			playhead += (now - previousTick) / 1000;
			previousTick = now;
			if (playhead >= endTime) {
				time = endTime;
				playing = false;
				return;
			}
			time = playhead;
			nextFrame = requestAnimationFrame(advance);
		});
		return () => {
			cancelAnimationFrame(nextFrame);
			voice?.stop();
		};
	});

	function scrubTo(moment: number) {
		playing = false;
		time = moment;
	}

	function openGameLine(event: SubmitEvent) {
		event.preventDefault();
		const gameLine = gameLineToOpen.trim();
		if (gameLine) source = { gameLine };
	}

	function openAudioFile(event: SubmitEvent) {
		event.preventDefault();
		const file = audioFileToOpen.trim();
		if (file) source = { file };
	}
</script>

<div class="workspace">
	<header>
		<label>
			Head
			<select bind:value={headKey}>
				{#each heads as { key, label } (key)}
					<option value={key}>{label}</option>
				{/each}
			</select>
		</label>

		<form onsubmit={openGameLine}>
			<label>
				Game line
				<input bind:value={gameLineToOpen} placeholder="Resource id or path" size="30" />
			</label>
			<button type="submit">Open</button>
		</form>

		<form onsubmit={openAudioFile}>
			<label>
				Audio file
				<input bind:value={audioFileToOpen} placeholder="Path to a recording" size="30" />
			</label>
			<button type="submit">Animate</button>
		</form>

		{#if line}
			<span class="line-name">{line.name}</span>
		{/if}
		{#if failure}
			<span class="failure" role="alert">{failure}</span>
		{/if}
	</header>

	{#if source}
		<section class="performance" aria-label="Performance">
			{#if isGameLine}
				<fieldset>
					<label>
						<input type="radio" bind:group={showsGenerated} value={false} />
						The game's animation
					</label>
					<label>
						<input type="radio" bind:group={showsGenerated} value={true} />
						Generated from its audio
					</label>
				</fieldset>
			{/if}
			<label>
				Articulation
				<input
					type="range"
					min="0.5"
					max="1.5"
					step="0.05"
					bind:value={articulation}
					disabled={!isGenerated}
				/>
			</label>
			<label>
				Liveliness
				<input
					type="range"
					min="0"
					max="1.5"
					step="0.05"
					bind:value={liveliness}
					disabled={!isGenerated}
				/>
			</label>
			<button onclick={() => (seed += 1)} disabled={!isGenerated}>New take</button>
		</section>
	{/if}

	{#if take}
		{#key source}
			<details class="saving">
				<summary>Save for the game</summary>
				<SaveForGame
					{take}
					lineOfAudio={'gameLine' in take.audio ? take.audio.gameLine : undefined}
				/>
			</details>
		{/key}
	{/if}

	<main>
		<HeadView {head} poses={line?.poses ?? null} {time} />
	</main>

	<footer>
		<div class="transport">
			<button onclick={() => (playing = !playing)} disabled={!line}>
				{playing ? 'Pause' : 'Play'}
			</button>
			<input
				type="range"
				aria-label="Playhead"
				min={line?.startTime ?? 0}
				max={line?.endTime ?? 1}
				step="any"
				bind:value={time}
				oninput={() => (playing = false)}
				disabled={!line}
			/>
			<output>{time.toFixed(2)} s</output>
		</div>
		{#if line}
			<div class="lanes">
				<Timeline {line} audio={speechAudio} {time} onscrub={scrubTo} />
			</div>
		{/if}
	</footer>
</div>

<style>
	.workspace {
		display: flex;
		flex-direction: column;
		height: 100vh;
	}

	header,
	.performance,
	.transport {
		padding: 0.6rem 0.9rem;
	}

	header,
	.performance,
	footer {
		background: var(--surface-raised);
		border-bottom: 1px solid var(--border);
	}

	.saving {
		padding: 0.5rem 0.9rem;
		background: var(--surface-raised);
		border-bottom: 1px solid var(--border);
	}

	.saving summary {
		color: var(--text-muted);
		cursor: pointer;
	}

	.saving[open] summary {
		margin-bottom: 0.6rem;
	}

	.lanes {
		max-height: 38vh;
		overflow-y: auto;
		overflow-anchor: none;
		border-top: 1px solid var(--border);
	}

	header,
	.performance,
	.transport,
	form,
	fieldset,
	label {
		display: flex;
		align-items: center;
	}

	header,
	.performance,
	.transport {
		gap: 1rem;
	}

	form,
	fieldset,
	label {
		gap: 0.5rem;
	}

	footer {
		border-top: 1px solid var(--border);
		border-bottom: none;
	}

	fieldset {
		margin: 0;
		padding: 0;
		border: none;
	}

	label {
		color: var(--text-muted);
	}

	main {
		flex: 1;
		min-height: 0;
		background: radial-gradient(circle at 50% 40%, #2a2c33, var(--surface-sunken));
	}

	.line-name {
		color: var(--text-muted);
	}

	.failure {
		color: var(--danger);
	}

	.transport input[type='range'] {
		flex: 1;
		padding: 0;
	}

	.performance input[type='range'] {
		padding: 0;
	}

	output {
		min-width: 5rem;
		text-align: right;
		font-variant-numeric: tabular-nums;
	}
</style>
