import type { Packet } from '../backend/packet.ts';
import type { Curve, LineDescription, TimedPhoneme } from '../backend/requests.ts';
import { PoseTrack } from '../head/pose_track.ts';

export class Line {
	readonly name: string;
	readonly startTime: number;
	readonly endTime: number;
	readonly curves: Curve[];
	readonly phonemes: TimedPhoneme[];
	readonly poses: PoseTrack;

	constructor(packet: Packet<LineDescription>) {
		const { name, startTime, endTime, curves, phonemes, poses } = packet.description;
		this.name = name;
		this.startTime = startTime;
		this.endTime = endTime;
		this.curves = curves;
		this.phonemes = phonemes;
		this.poses = new PoseTrack(poses, packet);
	}
}
