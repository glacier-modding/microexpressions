import { BufferAttribute, BufferGeometry } from 'three';
import type { Packet } from '../backend/packet.ts';
import type { HeadDescription, MeshDescription } from '../backend/requests.ts';
import { FLOATS_PER_MATRIX } from './skeleton.ts';

export class SkinnedSurface {
	readonly geometry = new BufferGeometry();
	readonly material: number;
	readonly #bindPositions: Float32Array;
	readonly #bindNormals: Float32Array;
	readonly #influenceBones: Uint8Array;
	readonly #influenceWeights: Float32Array;
	readonly #influencesPerVertex: number;
	readonly #positions: BufferAttribute;
	readonly #normals: BufferAttribute;
	readonly #blended = new Float32Array(FLOATS_PER_MATRIX);

	constructor(mesh: MeshDescription, packet: Packet<HeadDescription>) {
		this.material = mesh.material;
		this.#bindPositions = packet.floats(mesh.positions);
		this.#bindNormals = packet.floats(mesh.normals);
		this.#influenceBones = packet.bytes(mesh.influenceBones);
		this.#influenceWeights = packet.floats(mesh.influenceWeights);
		this.#influencesPerVertex = mesh.influencesPerVertex;
		this.#positions = new BufferAttribute(this.#bindPositions.slice(), 3);
		this.#normals = new BufferAttribute(this.#bindNormals.slice(), 3);

		this.geometry.setAttribute('position', this.#positions);
		this.geometry.setAttribute('normal', this.#normals);
		this.geometry.setAttribute(
			'uv',
			new BufferAttribute(packet.floats(mesh.textureCoordinates), 2)
		);
		this.geometry.setIndex(new BufferAttribute(packet.unsignedShorts(mesh.triangleCorners), 1));
	}

	deform(skinMatrices: Float32Array): void {
		const blended = this.#blended;
		const positions = this.#positions.array;
		const normals = this.#normals.array;
		const vertexCount = this.#influenceWeights.length / this.#influencesPerVertex;

		for (let vertex = 0; vertex < vertexCount; vertex++) {
			blended.fill(0);
			const firstInfluence = vertex * this.#influencesPerVertex;
			for (let slot = 0; slot < this.#influencesPerVertex; slot++) {
				const weight = this.#influenceWeights[firstInfluence + slot];
				if (weight === 0) continue;
				const matrix = this.#influenceBones[firstInfluence + slot] * FLOATS_PER_MATRIX;
				for (let entry = 0; entry < FLOATS_PER_MATRIX; entry++) {
					blended[entry] += weight * skinMatrices[matrix + entry];
				}
			}

			const x = vertex * 3;
			const y = x + 1;
			const z = x + 2;
			const px = this.#bindPositions[x];
			const py = this.#bindPositions[y];
			const pz = this.#bindPositions[z];
			positions[x] = blended[0] * px + blended[4] * py + blended[8] * pz + blended[12];
			positions[y] = blended[1] * px + blended[5] * py + blended[9] * pz + blended[13];
			positions[z] = blended[2] * px + blended[6] * py + blended[10] * pz + blended[14];

			const nx = this.#bindNormals[x];
			const ny = this.#bindNormals[y];
			const nz = this.#bindNormals[z];
			const turnedX = blended[0] * nx + blended[4] * ny + blended[8] * nz;
			const turnedY = blended[1] * nx + blended[5] * ny + blended[9] * nz;
			const turnedZ = blended[2] * nx + blended[6] * ny + blended[10] * nz;
			const length = Math.hypot(turnedX, turnedY, turnedZ) || 1;
			normals[x] = turnedX / length;
			normals[y] = turnedY / length;
			normals[z] = turnedZ / length;
		}

		this.#positions.needsUpdate = true;
		this.#normals.needsUpdate = true;
	}

	dispose(): void {
		this.geometry.dispose();
	}
}
