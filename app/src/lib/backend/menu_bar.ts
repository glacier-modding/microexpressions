import {
	CheckMenuItem,
	Menu,
	MenuItem,
	PredefinedMenuItem,
	Submenu
} from '@tauri-apps/api/menu';

export const SEPARATOR = 'separator';

export interface MenuAction {
	title: string;
	shortcut?: string;
	available?: boolean;
	/** Set on an action that is one of several choices, and true on the choice in effect. */
	chosen?: boolean;
	perform: () => void;
}

export type MenuEntry = MenuAction | typeof SEPARATOR;

export interface MenuSection {
	title: string;
	entries: MenuEntry[];
}

const WINDOW_MENU_TITLE = 'Window';

type Shown = ShownAction | PredefinedMenuItem;

interface ShownSection {
	submenu: Submenu;
	shown: Shown[];
}

export class MenuBar {
	#sections?: ShownSection[];
	#changes: Promise<void> = Promise.resolve();

	/** What a section holds may differ from one call to the next, but not which sections there are. */
	show(sections: MenuSection[]) {
		this.#afterEarlierChanges(async () => {
			this.#sections ??= await sectionsInAppMenu(sections.map(({ title }) => title));
			for (const [index, { entries }] of sections.entries()) {
				await this.#match(this.#sections[index], entries);
			}
		});
	}

	#afterEarlierChanges(change: () => Promise<void>) {
		this.#changes = this.#changes.then(change);
	}

	async #match(section: ShownSection, entries: MenuEntry[]) {
		if (haveSameShape(section.shown, entries)) {
			for (const [index, entry] of entries.entries()) {
				const shown = section.shown[index];
				if (shown instanceof ShownAction && entry !== SEPARATOR) await shown.update(entry);
			}
			return;
		}
		for (const item of section.shown.map(itemOf)) {
			await section.submenu.remove(item);
			await item.close();
		}
		section.shown = [];
		for (const entry of entries) section.shown.push(await this.#showing(entry));
		await section.submenu.insert(section.shown.map(itemOf), 0);
	}

	#showing(entry: MenuEntry): Promise<Shown> {
		return entry === SEPARATOR ? separator() : ShownAction.of(entry, this.#perform);
	}

	/** The platform flips the tick of an item that is picked, whatever the pick went on to choose. */
	#perform = (shown: ShownAction) => {
		shown.action.perform();
		this.#afterEarlierChanges(() => shown.showWhetherChosen());
	};
}

class ShownAction {
	action: MenuAction;
	readonly item: MenuItem | CheckMenuItem;

	private constructor(action: MenuAction, item: MenuItem | CheckMenuItem) {
		this.action = action;
		this.item = item;
	}

	static async of(action: MenuAction, perform: (shown: ShownAction) => void): Promise<ShownAction> {
		const options = {
			text: action.title,
			accelerator: action.shortcut,
			enabled: isAvailable(action),
			action: () => perform(shown)
		};
		const shown = new ShownAction(
			action,
			action.chosen === undefined
				? await MenuItem.new(options)
				: await CheckMenuItem.new({ ...options, checked: action.chosen })
		);
		return shown;
	}

	async update(action: MenuAction) {
		const previous = this.action;
		this.action = action;
		if (action.title !== previous.title) await this.item.setText(action.title);
		if (isAvailable(action) !== isAvailable(previous)) {
			await this.item.setEnabled(isAvailable(action));
		}
		if (action.chosen !== previous.chosen) await this.showWhetherChosen();
	}

	async showWhetherChosen() {
		if (this.item instanceof CheckMenuItem) await this.item.setChecked(this.action.chosen ?? false);
	}
}

function isAvailable(action: MenuAction): boolean {
	return action.available ?? true;
}

function itemOf(shown: Shown): MenuItem | CheckMenuItem | PredefinedMenuItem {
	return shown instanceof ShownAction ? shown.item : shown;
}

function separator(): Promise<PredefinedMenuItem> {
	return PredefinedMenuItem.new({ item: 'Separator' });
}

/** Entries that differ only in ways an item already in the menu can be changed to show. */
function haveSameShape(shown: Shown[], entries: MenuEntry[]): boolean {
	return (
		shown.length === entries.length &&
		entries.every((entry, index) => {
			const existing = shown[index];
			if (entry === SEPARATOR || !(existing instanceof ShownAction)) {
				return entry === SEPARATOR && !(existing instanceof ShownAction);
			}
			return (
				existing.action.shortcut === entry.shortcut &&
				(existing.action.chosen === undefined) === (entry.chosen === undefined)
			);
		})
	);
}

async function sectionsInAppMenu(titles: string[]): Promise<ShownSection[]> {
	const menu = await Menu.default();
	const sections: ShownSection[] = [];
	for (const title of titles) {
		sections.push({ submenu: await submenuTitled(title, menu), shown: [] });
	}
	await menu.setAsAppMenu();
	return sections;
}

/** A menu every app has keeps its own items, below a separator. */
async function submenuTitled(title: string, menu: Menu): Promise<Submenu> {
	const items = await menu.items();
	const titles = await Promise.all(items.map((item) => item.text()));
	const existing = items[titles.indexOf(title)];
	if (existing instanceof Submenu) {
		await existing.prepend(await separator());
		return existing;
	}
	const added = await Submenu.new({ text: title });
	const windowMenuAt = titles.indexOf(WINDOW_MENU_TITLE);
	await (windowMenuAt < 0 ? menu.append(added) : menu.insert(added, windowMenuAt));
	return added;
}
