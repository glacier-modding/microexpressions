<script lang="ts">
	import { untrack } from 'svelte';
	import {
		saveForGame,
		type LineInGame,
		type Platform,
		type SavedLine,
		type Take
	} from '#lib/backend/requests.ts';
	import LineField from '#lib/line/LineField.svelte';

	interface Props {
		take: Take;
		/** The game line the audio came from, which the take replaces unless another is named. */
		lineOfAudio?: string;
	}

	let { take, lineOfAudio }: Props = $props();

	let replacesALine = $state(true);
	let replacedLine = $state(untrack(() => lineOfAudio) ?? '');
	let newLineName = $state('');
	let platform = $state<Platform>('pc');
	let folder = $state('');
	let saving = $state(false);
	let saved = $state<SavedLine>();
	let failure = $state<string>();
	let form: HTMLFormElement;

	const line = $derived<LineInGame>(
		replacesALine ? { replaced: replacedLine.trim() } : { added: newLineName.trim() }
	);
	const nameOfLine = $derived('replaced' in line ? line.replaced : line.added);
	const readyToSave = $derived(nameOfLine !== '' && folder.trim() !== '' && !saving);

	$effect(() => {
		void take;
		saved = undefined;
		failure = undefined;
	});

	/** Saves once everything is filled in, and until then points at what is missing. */
	export function submit() {
		form.requestSubmit();
	}

	async function save(event: SubmitEvent) {
		event.preventDefault();
		if (!readyToSave) return;
		saving = true;
		try {
			saved = await saveForGame(take, line, platform, folder.trim());
			failure = undefined;
		} catch (error) {
			saved = undefined;
			failure = error instanceof Error ? error.message : String(error);
		} finally {
			saving = false;
		}
	}
</script>

<form bind:this={form} onsubmit={save}>
	<fieldset>
		<label>
			<input type="radio" bind:group={replacesALine} value={true} />
			Replaces
		</label>
		<LineField
			bind:value={replacedLine}
			aria-label="Line it replaces"
			placeholder="Resource id or path of a game line"
			size={28}
			disabled={!replacesALine}
			required
		/>
		<label>
			<input type="radio" bind:group={replacesALine} value={false} />
			New line
		</label>
		<input
			bind:value={newLineName}
			aria-label="Name of the new line"
			placeholder="mymod/guard/Greeting_001"
			size="24"
			disabled={replacesALine}
			required
		/>
	</fieldset>
	<label>
		For
		<select bind:value={platform}>
			<option value="pc">Windows</option>
			<option value="macos">Mac</option>
		</select>
	</label>
	<label>
		Into
		<input bind:value={folder} placeholder="A content folder of your mod" size="30" required />
	</label>
	<button type="submit" disabled={!readyToSave}>Save</button>
</form>

{#if saved}
	<dl>
		<dt>Saved</dt>
		<dd>{saved.file}</dd>
		<dt>Animation</dt>
		<dd>{saved.animSetPath}</dd>
		<dt>Plays with</dt>
		<dd>{saved.voicePath}</dd>
	</dl>
{/if}
{#if failure}
	<p class="failure" role="alert">{failure}</p>
{/if}

<style>
	form,
	fieldset,
	label {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}

	form {
		flex-wrap: wrap;
		gap: 0.6rem 1rem;
	}

	fieldset {
		margin: 0;
		padding: 0;
		border: none;
	}

	label {
		color: var(--text-muted);
	}

	dl {
		display: grid;
		grid-template-columns: max-content 1fr;
		gap: 0.2rem 0.8rem;
		margin: 0.6rem 0 0;
		font-size: 0.85rem;
	}

	dt {
		color: var(--text-muted);
	}

	dd {
		margin: 0;
		overflow-wrap: anywhere;
		user-select: all;
	}

	.failure {
		margin: 0.6rem 0 0;
		color: var(--danger);
	}
</style>
