import type { Packet } from '../backend/packet.ts';
import type { HeadDescription } from '../backend/requests.ts';
import type { PoseTrack } from './pose_track.ts';
import { Skeleton } from './skeleton.ts';
import { SkinnedSurface } from './skinned_surface.ts';

export class Head {
	readonly surfaces: SkinnedSurface[];
	readonly #skeleton: Skeleton;

	constructor(packet: Packet<HeadDescription>) {
		this.#skeleton = new Skeleton(packet.description.bones);
		this.surfaces = packet.description.meshes.map((mesh) => new SkinnedSurface(mesh, packet));
	}

	pose(track: PoseTrack | null, time: number): void {
		this.#skeleton.resetToBindPose();
		track?.pose(this.#skeleton, time);
		this.#skeleton.updateSkinMatrices();
		for (const surface of this.surfaces) {
			surface.deform(this.#skeleton.skinMatrices);
		}
	}

	dispose(): void {
		for (const surface of this.surfaces) {
			surface.dispose();
		}
	}
}
