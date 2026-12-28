import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { answerTo, PATIENCE_MS } from './offline';
import { fetchMock, installFakes, removeFakes } from './testing';

beforeEach(installFakes);
afterEach(removeFakes);

const HOME = 'https://home.local';
const files = new Set(['/app.js']);
const kept = new Map([
	['/', new Response('kept page')],
	['/app.js', new Response('kept script')]
]);

function asked(path: string, { method = 'GET', mode = 'cors' as RequestMode, cache = kept } = {}) {
	const request = { url: new URL(path, HOME).href, method, mode };
	const open = async () => ({ match: async (key: unknown) => cache.get(key as string)?.clone() });
	return { request, answer: answerTo(request, HOME, files, open) };
}
const opened = (cache = kept) => asked('/', { mode: 'navigate', cache });
const text = async (answer?: Promise<Response>) => (await answer!).text();

test('the page comes from the home when it answers, so an update shows at once', async () => {
	fetchMock.mockResolvedValue(new Response('new page'));
	const { request, answer } = opened();
	expect(await text(answer)).toBe('new page');
	expect(fetchMock).toHaveBeenCalledExactlyOnceWith(request);
});

test('the kept page is shown when the home cannot be reached or is not well', async () => {
	fetchMock.mockRejectedValueOnce(new TypeError('offline'));
	expect(await text(opened().answer)).toBe('kept page');
	fetchMock.mockResolvedValueOnce(new Response('bad gateway', { status: 502 }));
	expect(await text(opened().answer)).toBe('kept page');
	const history = asked('/anything', { mode: 'navigate' });
	fetchMock.mockRejectedValueOnce(new TypeError('offline'));
	expect(await text(history.answer)).toBe('kept page');
});

test('the kept page is shown when the home takes too long', async () => {
	fetchMock.mockReturnValue(new Promise(() => {}));
	const shown = vi.fn();
	const answer = text(opened().answer).then(shown);
	await vi.advanceTimersByTimeAsync(PATIENCE_MS - 1);
	expect(shown).not.toHaveBeenCalled();
	await vi.advanceTimersByTimeAsync(1);
	await answer;
	expect(shown).toHaveBeenCalledExactlyOnceWith('kept page');
});

test('without a kept page, what the home answers is shown, however late', async () => {
	const none = new Map<string, Response>();
	fetchMock.mockResolvedValueOnce(new Response('bad gateway', { status: 502 }));
	expect(await text(opened(none).answer)).toBe('bad gateway');

	let answered = (_: Response) => {};
	fetchMock.mockReturnValueOnce(new Promise((resolve) => (answered = resolve)));
	const { answer } = opened(none);
	await vi.advanceTimersByTimeAsync(PATIENCE_MS);
	answered(new Response('late page'));
	expect(await text(answer)).toBe('late page');
});

test('the files of the dashboard are kept, and asked of the home if they are missing', async () => {
	expect(await text(asked('/app.js').answer)).toBe('kept script');
	expect(fetchMock).not.toHaveBeenCalled();

	fetchMock.mockResolvedValue(new Response('script'));
	const missing = asked('/app.js', { cache: new Map() });
	expect(await text(missing.answer)).toBe('script');
	expect(fetchMock).toHaveBeenCalledExactlyOnceWith(missing.request);
});

test('what only the home can answer is left to it', () => {
	expect(asked('/api/devices').answer).toBeUndefined();
	expect(asked('/api/backups/download', { mode: 'navigate' }).answer).toBeUndefined();
	expect(asked('/app.js', { method: 'POST' }).answer).toBeUndefined();
	expect(asked('https://elsewhere.example/app.js').answer).toBeUndefined();
	expect(asked('/other.js').answer).toBeUndefined();
	expect(fetchMock).not.toHaveBeenCalled();
});
