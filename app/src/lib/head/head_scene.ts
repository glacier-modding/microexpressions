import {
	Box3,
	DirectionalLight,
	Group,
	HemisphereLight,
	Mesh,
	MeshStandardMaterial,
	PerspectiveCamera,
	Scene,
	Vector3,
	WebGLRenderer
} from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import type { Head } from './head.ts';
import type { PoseTrack } from './pose_track.ts';

const FIELD_OF_VIEW_DEGREES = 28;
const FRAMING_MARGIN = 1.1;
const UNTEXTURED_SKIN = 0xb9a497;

export class HeadScene {
	readonly #renderer: WebGLRenderer;
	readonly #scene = new Scene();
	readonly #camera = new PerspectiveCamera(FIELD_OF_VIEW_DEGREES, 1, 0.01, 50);
	readonly #controls: OrbitControls;
	readonly #gameSpace = new Group();
	readonly #material = new MeshStandardMaterial({ color: UNTEXTURED_SKIN, roughness: 0.65 });
	readonly #resizeObserver: ResizeObserver;
	#head: Head | null = null;
	#renderQueued = false;

	constructor(canvas: HTMLCanvasElement) {
		this.#renderer = new WebGLRenderer({ canvas, antialias: true, alpha: true });
		this.#renderer.setPixelRatio(window.devicePixelRatio);

		this.#gameSpace.rotation.x = -Math.PI / 2;
		const keyLight = new DirectionalLight(0xffffff, 2.4);
		keyLight.position.set(-0.6, 0.8, 1);
		this.#camera.add(keyLight);
		this.#scene.add(this.#gameSpace, this.#camera, new HemisphereLight(0xdfe6f2, 0x30282a, 1.1));

		this.#controls = new OrbitControls(this.#camera, canvas);
		this.#controls.addEventListener('change', this.#queueRender);

		this.#resizeObserver = new ResizeObserver(() => this.#fitCanvas(canvas));
		this.#resizeObserver.observe(canvas);
		this.#fitCanvas(canvas);
	}

	present(head: Head | null, poses: PoseTrack | null, time: number): void {
		if (head !== this.#head) {
			this.#replaceHead(head);
		}
		head?.pose(poses, time);
		this.#queueRender();
	}

	dispose(): void {
		this.#resizeObserver.disconnect();
		this.#controls.dispose();
		this.#material.dispose();
		this.#renderer.dispose();
	}

	#replaceHead(head: Head | null): void {
		this.#gameSpace.clear();
		this.#head = head;
		if (!head) return;

		for (const surface of head.surfaces) {
			const mesh = new Mesh(surface.geometry, this.#material);
			mesh.frustumCulled = false;
			this.#gameSpace.add(mesh);
		}
		this.#frame();
	}

	#frame(): void {
		this.#gameSpace.updateMatrixWorld(true);
		const bounds = new Box3().setFromObject(this.#gameSpace);
		const size = bounds.getSize(new Vector3());
		const centre = bounds.getCenter(new Vector3());
		const halfFieldOfView = (FIELD_OF_VIEW_DEGREES * Math.PI) / 360;
		const widestHalfExtent = Math.max(size.y, size.x / this.#camera.aspect) / 2;
		const distance = (widestHalfExtent * FRAMING_MARGIN) / Math.tan(halfFieldOfView);
		this.#camera.position.set(centre.x, centre.y, centre.z + size.z / 2 + distance);
		this.#controls.target.copy(centre);
		this.#controls.update();
	}

	#fitCanvas(canvas: HTMLCanvasElement): void {
		const { clientWidth, clientHeight } = canvas;
		if (clientWidth === 0 || clientHeight === 0) return;
		this.#renderer.setSize(clientWidth, clientHeight, false);
		this.#camera.aspect = clientWidth / clientHeight;
		this.#camera.updateProjectionMatrix();
		this.#queueRender();
	}

	#queueRender = (): void => {
		if (this.#renderQueued) return;
		this.#renderQueued = true;
		requestAnimationFrame(() => {
			this.#renderQueued = false;
			this.#renderer.render(this.#scene, this.#camera);
		});
	};
}
