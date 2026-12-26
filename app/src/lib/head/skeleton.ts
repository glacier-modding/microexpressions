import { Matrix4, Quaternion, Vector3 } from 'three';
import type { BoneDescription } from '../backend/requests.ts';

export const FLOATS_PER_MATRIX = 16;

const UNIT_SCALE = new Vector3(1, 1, 1);

export class Skeleton {
	readonly skinMatrices: Float32Array;
	readonly #parents: (number | null)[];
	readonly #bindLocal: Matrix4[];
	readonly #inverseBindWorld: Matrix4[];
	readonly #local: Matrix4[];
	readonly #world: Matrix4[];
	readonly #skinMatrix = new Matrix4();

	constructor(bones: BoneDescription[]) {
		bones.forEach((bone, index) => {
			if (bone.parent !== null && bone.parent >= index) {
				throw new Error(`bone ${bone.name} is listed before its parent`);
			}
		});
		this.#parents = bones.map((bone) => bone.parent);
		this.#bindLocal = bones.map((bone) =>
			new Matrix4().compose(
				new Vector3(...bone.bindPosition),
				new Quaternion(...bone.bindRotation),
				UNIT_SCALE
			)
		);
		this.#local = this.#bindLocal.map((matrix) => matrix.clone());
		this.#world = bones.map(() => new Matrix4());
		this.#updateWorld();
		this.#inverseBindWorld = this.#world.map((matrix) => matrix.clone().invert());
		this.skinMatrices = new Float32Array(bones.length * FLOATS_PER_MATRIX);
		this.updateSkinMatrices();
	}

	resetToBindPose(): void {
		this.#local.forEach((local, bone) => local.copy(this.#bindLocal[bone]));
	}

	place(bone: number, position: Vector3, rotation: Quaternion, scale: Vector3): void {
		this.#local[bone].compose(position, rotation, scale);
	}

	updateSkinMatrices(): void {
		this.#updateWorld();
		this.#world.forEach((world, bone) => {
			this.#skinMatrix
				.multiplyMatrices(world, this.#inverseBindWorld[bone])
				.toArray(this.skinMatrices, bone * FLOATS_PER_MATRIX);
		});
	}

	#updateWorld(): void {
		this.#local.forEach((local, bone) => {
			const parent = this.#parents[bone];
			if (parent === null) {
				this.#world[bone].copy(local);
			} else {
				this.#world[bone].multiplyMatrices(this.#world[parent], local);
			}
		});
	}
}
