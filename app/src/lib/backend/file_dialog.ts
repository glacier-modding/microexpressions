import { open } from '@tauri-apps/plugin-dialog';

const RECORDING_EXTENSIONS = ['wav', 'ogg', 'flac', 'mp3', 'm4a', 'aac', 'aiff', 'wwes', 'wem'];

export async function browseForRecording(): Promise<string | undefined> {
	const recording = await open({
		title: 'Choose a recording',
		filters: [{ name: 'Recordings', extensions: RECORDING_EXTENSIONS }]
	});
	return recording ?? undefined;
}

export async function browseForGameFolder(): Promise<string | undefined> {
	const folder = await open({ title: "Choose the game's folder", directory: true });
	return folder ?? undefined;
}
