import type { Packet } from '../backend/packet.ts';
import type { AudioDescription } from '../backend/requests.ts';

let sharedOutput: AudioContext | undefined;

function output(): AudioContext {
	return (sharedOutput ??= new AudioContext());
}

export class SpeechAudio {
	readonly #samples: AudioBuffer;
	#voice?: AudioBufferSourceNode;

	private constructor(samples: AudioBuffer) {
		this.#samples = samples;
	}

	static async decoding(packet: Packet<AudioDescription>): Promise<SpeechAudio> {
		const encoded = packet.bytes(packet.description.encoded).slice();
		return new SpeechAudio(await output().decodeAudioData(encoded.buffer));
	}

	get duration(): number {
		return this.#samples.duration;
	}

	/** The quietest and loudest sample in each of a number of equal stretches of the audio. */
	extremes(stretchCount: number): { lowest: Float32Array; highest: Float32Array } {
		const samples = this.#samples.getChannelData(0);
		const lowest = new Float32Array(stretchCount);
		const highest = new Float32Array(stretchCount);
		const samplesPerStretch = samples.length / stretchCount;
		for (let stretch = 0; stretch < stretchCount; stretch++) {
			const from = Math.floor(stretch * samplesPerStretch);
			const until = Math.max(from + 1, Math.floor((stretch + 1) * samplesPerStretch));
			for (let index = from; index < until && index < samples.length; index++) {
				lowest[stretch] = Math.min(lowest[stretch], samples[index]);
				highest[stretch] = Math.max(highest[stretch], samples[index]);
			}
		}
		return { lowest, highest };
	}

	/** A line's clock starts where its audio does, and most lines begin moving before that. */
	playFrom(lineTime: number) {
		this.stop();
		if (lineTime >= this.duration) return;

		const speaker = output();
		void speaker.resume();
		const voice = speaker.createBufferSource();
		voice.buffer = this.#samples;
		voice.connect(speaker.destination);
		voice.start(speaker.currentTime + Math.max(0, -lineTime), Math.max(0, lineTime));
		this.#voice = voice;
	}

	stop() {
		this.#voice?.stop();
		this.#voice = undefined;
	}
}
