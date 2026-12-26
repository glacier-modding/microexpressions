export interface Span {
	offset: number;
	count: number;
}

const LENGTH_FIELD_SIZE = 4;
const ALIGNMENT = 4;

export class Packet<Description> {
	readonly description: Description;
	readonly #bytes: ArrayBuffer;
	readonly #numbersStart: number;

	constructor(bytes: ArrayBuffer) {
		const descriptionLength = new DataView(bytes).getUint32(0, true);
		const description = new Uint8Array(bytes, LENGTH_FIELD_SIZE, descriptionLength);
		this.description = JSON.parse(new TextDecoder().decode(description));
		this.#bytes = bytes;
		this.#numbersStart =
			LENGTH_FIELD_SIZE + Math.ceil(descriptionLength / ALIGNMENT) * ALIGNMENT;
	}

	floats(span: Span): Float32Array {
		return new Float32Array(this.#bytes, this.#numbersStart + span.offset, span.count);
	}

	unsignedShorts(span: Span): Uint16Array {
		return new Uint16Array(this.#bytes, this.#numbersStart + span.offset, span.count);
	}

	bytes(span: Span): Uint8Array {
		return new Uint8Array(this.#bytes, this.#numbersStart + span.offset, span.count);
	}
}
