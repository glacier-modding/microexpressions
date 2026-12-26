import type { Curve, CurveKey } from '../backend/requests.ts';

export function valueAt(curve: Curve, time: number): number {
	const { keys } = curve;
	if (keys.length === 0) return 0;

	let after = 0;
	let end = keys.length;
	while (after < end) {
		const middle = (after + end) >> 1;
		if (keys[middle].time <= time) after = middle + 1;
		else end = middle;
	}
	if (after === 0) return keys[0].value;
	if (after === keys.length) return keys[keys.length - 1].value;
	return eased(keys[after - 1], keys[after], time);
}

function eased(from: CurveKey, to: CurveKey, time: number): number {
	const secondsApart = to.time - from.time;
	if (secondsApart <= Number.EPSILON) return from.value;

	const progress = (time - from.time) / secondsApart;
	const departure = from.slopeOut * secondsApart;
	const arrival = to.slopeIn * secondsApart;
	const cubic = 2 * from.value - 2 * to.value + departure + arrival;
	const quadratic = 3 * to.value - 3 * from.value - 2 * departure - arrival;
	return ((cubic * progress + quadratic) * progress + departure) * progress + from.value;
}

export function valueRange(curve: Curve): { lowest: number; highest: number } {
	let lowest = 0;
	let highest = 0;
	for (const { value } of curve.keys) {
		lowest = Math.min(lowest, value);
		highest = Math.max(highest, value);
	}
	return { lowest, highest };
}
