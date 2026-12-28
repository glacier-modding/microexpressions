<script lang="ts">
	import type { HTMLInputAttributes } from 'svelte/elements';
	import { suggestLines, type LineSuggestion } from '#lib/backend/requests.ts';

	interface Props extends Omit<HTMLInputAttributes, 'value'> {
		value: string;
		onpick?: (line: string) => void;
	}

	let { value = $bindable(), onpick, ...attributes }: Props = $props();

	const SLOW_AFTER_MILLISECONDS = 300;
	const listId = $props.id();

	let field: HTMLInputElement;
	let list = $state<HTMLUListElement>();
	let offering = $state(false);
	let suggestions = $state.raw<LineSuggestion[]>([]);
	let highlighted = $state<number>();
	let slow = $state(false);
	let typedSinceAsking: string | undefined;
	let asking = false;

	export function focus() {
		field.focus();
		field.select();
	}

	/** The first question waits for every line of the game to be listed, so only one is out at a time. */
	async function suggestFor(typed: string) {
		typedSinceAsking = typed;
		if (asking) return;

		asking = true;
		const becomingSlow = setTimeout(() => (slow = true), SLOW_AFTER_MILLISECONDS);
		while (typedSinceAsking !== undefined) {
			const asked = typedSinceAsking;
			typedSinceAsking = undefined;
			const found = await suggestLines(asked).catch(() => []);
			if (typedSinceAsking === undefined) {
				suggestions = found;
				highlighted = undefined;
			}
		}
		clearTimeout(becomingSlow);
		slow = false;
		asking = false;
	}

	$effect(() => {
		if (offering) suggestFor(value);
	});

	$effect(() => {
		if (highlighted !== undefined) list?.children[highlighted]?.scrollIntoView({ block: 'nearest' });
	});

	function foldersOf(line: string): string {
		return line.slice(0, line.lastIndexOf('/') + 1);
	}

	function completing({ id, path }: LineSuggestion): string {
		return id.startsWith(value.trim().toUpperCase()) ? id : (path ?? id);
	}

	function pick(suggestion: LineSuggestion) {
		value = completing(suggestion);
		offering = false;
		onpick?.(value);
	}

	function steer(event: KeyboardEvent) {
		if (!offering) return;

		if (event.key === 'Escape') {
			offering = false;
		} else if (event.key === 'Enter') {
			if (highlighted === undefined) {
				offering = false;
			} else {
				event.preventDefault();
				pick(suggestions[highlighted]);
			}
		} else if ((event.key === 'ArrowDown' || event.key === 'ArrowUp') && suggestions.length > 0) {
			event.preventDefault();
			const step = event.key === 'ArrowDown' ? 1 : -1;
			const from = highlighted ?? (step > 0 ? -1 : 0);
			highlighted = (from + step + suggestions.length) % suggestions.length;
		}
	}
</script>

<span class="line-field">
	<input
		{...attributes}
		bind:this={field}
		bind:value
		role="combobox"
		aria-autocomplete="list"
		aria-expanded={offering && suggestions.length > 0}
		aria-controls={listId}
		aria-activedescendant={highlighted === undefined ? undefined : `${listId}-${highlighted}`}
		autocomplete="off"
		autocapitalize="off"
		spellcheck="false"
		onfocus={() => (offering = true)}
		oninput={() => (offering = true)}
		onblur={() => (offering = false)}
		onkeydown={steer}
	/>
	{#if offering && (suggestions.length > 0 || slow)}
		<ul
			id={listId}
			role="listbox"
			bind:this={list}
			onmousedown={(event) => event.preventDefault()}
		>
			{#each suggestions as suggestion, index (suggestion.id)}
				<li
					id="{listId}-{index}"
					role="option"
					aria-selected={index === highlighted}
					onmousedown={() => pick(suggestion)}
					onpointermove={() => (highlighted = index)}
				>
					<span class="name">{suggestion.line.slice(foldersOf(suggestion.line).length)}</span>
					<span class="id">{suggestion.id}</span>
					<span class="folders">{foldersOf(suggestion.line)}</span>
				</li>
			{:else}
				<li class="waiting" role="option" aria-selected="false" aria-disabled="true">
					<span class="spinner" aria-hidden="true"></span>
					Listing the game's lines…
				</li>
			{/each}
		</ul>
	{/if}
</span>

<style>
	.line-field {
		position: relative;
	}

	ul {
		position: absolute;
		z-index: 1;
		top: 100%;
		left: 0;
		box-sizing: border-box;
		width: max-content;
		min-width: 100%;
		max-width: min(46rem, 70vw);
		max-height: 19rem;
		margin: 3px 0 0;
		padding: 0.25rem 0;
		overflow-y: auto;
		list-style: none;
		color: var(--text);
		background: var(--surface-raised);
		border: 1px solid var(--border);
		border-radius: var(--radius);
		box-shadow: 0 8px 24px rgb(0 0 0 / 0.45);
	}

	li {
		display: grid;
		grid-template-columns: 1fr auto;
		gap: 0.1rem 1.2rem;
		align-items: baseline;
		padding: 0.3rem 0.7rem;
		cursor: pointer;
	}

	li[aria-selected='true'] {
		background: var(--border);
	}

	.name,
	.folders {
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}

	.folders {
		grid-column: 1 / -1;
	}

	.folders,
	.id,
	.waiting {
		font-size: 0.85rem;
		color: var(--text-muted);
	}

	.id {
		font-family: ui-monospace, monospace;
	}

	.waiting {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		cursor: default;
	}

	.spinner {
		box-sizing: border-box;
		width: 0.9rem;
		height: 0.9rem;
		border: 2px solid var(--border);
		border-top-color: var(--text-muted);
		border-radius: 50%;
		animation: turning 0.8s linear infinite;
	}

	@keyframes turning {
		to {
			transform: rotate(1turn);
		}
	}
</style>
