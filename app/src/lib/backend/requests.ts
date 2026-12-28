import { invoke } from '@tauri-apps/api/core';
import { Packet, type Span } from './packet.ts';

export interface HeadSummary {
	key: string;
	label: string;
	actor: string;
}

export interface Summary {
	packageCount: number;
	heads: HeadSummary[];
}

export interface BoneDescription {
	name: string;
	parent: number | null;
	bindPosition: [x: number, y: number, z: number];
	bindRotation: [x: number, y: number, z: number, w: number];
}

export interface MeshDescription {
	material: number;
	influencesPerVertex: number;
	positions: Span;
	normals: Span;
	textureCoordinates: Span;
	influenceBones: Span;
	influenceWeights: Span;
	triangleCorners: Span;
}

export interface HeadDescription {
	bones: BoneDescription[];
	meshes: MeshDescription[];
}

export interface CurveKey {
	time: number;
	value: number;
	slopeIn: number;
	slopeOut: number;
}

export interface Curve {
	name: string;
	keys: CurveKey[];
}

export interface PoseTrackDescription {
	startTime: number;
	frameRate: number;
	frameCount: number;
	rigBones: number[];
	floatsPerBone: number;
	values: Span;
}

export interface TimedPhoneme {
	phoneme: string;
	time: number;
}

export interface LineDescription {
	name: string;
	startTime: number;
	endTime: number;
	audioSourcePath: string;
	curves: Curve[];
	phonemes: TimedPhoneme[];
	poses: PoseTrackDescription;
}

export interface AudioDescription {
	encoded: Span;
}

export type AudioSource = { file: string } | { gameLine: string };

export interface PerformanceOptions {
	articulation: number;
	liveliness: number;
	seed: number;
}

export interface Take extends PerformanceOptions {
	audio: AudioSource;
	head: string;
}

export type LineInGame = { replaced: string } | { added: string };

export type Platform = 'pc' | 'macos';

export interface SavedLine {
	file: string;
	animSetPath: string;
	voicePath: string;
}

export interface LineSuggestion {
	id: string;
	line: string;
	path: string | null;
}

type Request =
	| { command: 'summary' }
	| { command: 'head'; head: string }
	| { command: 'gameLine'; line: string; head: string }
	| { command: 'audio'; audio: AudioSource }
	| ({ command: 'performance' } & Take)
	| ({ command: 'save'; line: LineInGame; platform: Platform; folder: string } & Take)
	| { command: 'poses'; head: string; curves: Curve[]; startTime: number; endTime: number }
	| { command: 'lineSuggestions'; typed: string };

async function ask<Description>(request: Request): Promise<Packet<Description>> {
	return new Packet(await invoke<ArrayBuffer>('answer', { request }));
}

export function rememberedGameFolder(): Promise<string | null> {
	return invoke('game_folder');
}

export function gameFolderInSteam(): Promise<string | null> {
	return invoke('steam_game_folder');
}

export function openGameIn(folder: string): Promise<void> {
	return invoke('choose_game_folder', { folder });
}

export async function loadSummary(): Promise<Summary> {
	return (await ask<Summary>({ command: 'summary' })).description;
}

export function loadHead(head: string): Promise<Packet<HeadDescription>> {
	return ask({ command: 'head', head });
}

export function loadGameLine(line: string, head: string): Promise<Packet<LineDescription>> {
	return ask({ command: 'gameLine', line, head });
}

export function loadAudio(audio: AudioSource): Promise<Packet<AudioDescription>> {
	return ask({ command: 'audio', audio });
}

export function loadPerformance(take: Take): Promise<Packet<LineDescription>> {
	return ask({ command: 'performance', ...take });
}

export async function saveForGame(
	take: Take,
	line: LineInGame,
	platform: Platform,
	folder: string
): Promise<SavedLine> {
	const saved = await ask<SavedLine>({ command: 'save', ...take, line, platform, folder });
	return saved.description;
}

export function bakePoses(
	head: string,
	curves: Curve[],
	startTime: number,
	endTime: number
): Promise<Packet<PoseTrackDescription>> {
	return ask({ command: 'poses', head, curves, startTime, endTime });
}

export async function suggestLines(typed: string): Promise<LineSuggestion[]> {
	return (await ask<LineSuggestion[]>({ command: 'lineSuggestions', typed })).description;
}
