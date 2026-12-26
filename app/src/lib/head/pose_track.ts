import { Quaternion, Vector3 } from 'three';
import type { Packet } from '../backend/packet.ts';
import type { PoseTrackDescription } from '../backend/requests.ts';
import type { Skeleton } from './skeleton.ts';

const POSITION_OFFSET = 0;
const ROTATION_OFFSET = 3;
const SCALE_OFFSET = 7;

export class PoseTrack {
	readonly startTime: number;
	readonly #frameRate: number;
	readonly #frameCount: number;
	readonly #rigBones: number[];
	readonly #floatsPerFrame: number;
	readonly #floatsPerBone: number;
	readonly #values: Float32Array;

	readonly #position = new Vector3();
	readonly #rotation = new Quaternion();
	readonly #scale = new Vector3();
	readonly #laterPosition = new Vector3();
	readonly #laterRotation = new Quaternion();
	readonly #laterScale = new Vector3();

	constructor(description: PoseTrackDescription, packet: Packet<unknown>) {
		this.startTime = description.startTime;
		this.#frameRate = description.frameRate;
		this.#frameCount = description.frameCount;
		this.#rigBones = description.rigBones;
		this.#floatsPerBone = description.floatsPerBone;
		this.#floatsPerFrame = description.rigBones.length * description.floatsPerBone;
		this.#values = packet.floats(description.values);
	}

	pose(skeleton: Skeleton, time: number): void {
		const lastFrame = this.#frameCount - 1;
		const frame = Math.min(Math.max((time - this.startTime) * this.#frameRate, 0), lastFrame);
		const earlierFrame = Math.floor(frame);
		const laterFrame = Math.min(earlierFrame + 1, lastFrame);
		const blend = frame - earlierFrame;

		this.#rigBones.forEach((rigBone, slot) => {
			const earlier = earlierFrame * this.#floatsPerFrame + slot * this.#floatsPerBone;
			const later = laterFrame * this.#floatsPerFrame + slot * this.#floatsPerBone;
			this.#position
				.fromArray(this.#values, earlier + POSITION_OFFSET)
				.lerp(this.#laterPosition.fromArray(this.#values, later + POSITION_OFFSET), blend);
			this.#rotation
				.fromArray(this.#values, earlier + ROTATION_OFFSET)
				.slerp(this.#laterRotation.fromArray(this.#values, later + ROTATION_OFFSET), blend);
			this.#scale
				.fromArray(this.#values, earlier + SCALE_OFFSET)
				.lerp(this.#laterScale.fromArray(this.#values, later + SCALE_OFFSET), blend);
			skeleton.place(rigBone, this.#position, this.#rotation, this.#scale);
		});
	}
}
