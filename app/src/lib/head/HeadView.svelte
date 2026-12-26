<script lang="ts">
	import type { Head } from './head.ts';
	import { HeadScene } from './head_scene.ts';
	import type { PoseTrack } from './pose_track.ts';

	interface Props {
		head: Head | null;
		poses: PoseTrack | null;
		time: number;
	}

	let { head, poses, time }: Props = $props();

	let canvas: HTMLCanvasElement;
	let scene = $state.raw<HeadScene>();

	$effect(() => {
		const created = new HeadScene(canvas);
		scene = created;
		return () => created.dispose();
	});

	$effect(() => {
		scene?.present(head, poses, time);
	});
</script>

<canvas bind:this={canvas}></canvas>

<style>
	canvas {
		display: block;
		width: 100%;
		height: 100%;
	}
</style>
