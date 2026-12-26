const BRIDGE_PATH = '/api';

export async function send(request: object): Promise<ArrayBuffer> {
	const response = await fetch(BRIDGE_PATH, { method: 'POST', body: JSON.stringify(request) });
	if (!response.ok) {
		throw new Error(await response.text());
	}
	return response.arrayBuffer();
}
