/** The page every address shows. */
export const PAGE = '/';

/** How long the home has to send the page before the one kept on the device is shown. */
export const PATIENCE_MS = 3000;

/**
 * Answers for the home when it cannot be reached, with the files kept on the device. What the
 * devices do is never kept, so an old state is never shown as the actual one. Returns undefined
 * for a request that only the home can answer.
 */
export function answerTo(
	request: Pick<Request, 'url' | 'method' | 'mode'>,
	origin: string,
	files: Set<string>,
	open: () => Promise<Pick<Cache, 'match'>>
): Promise<Response> | undefined {
	const url = new URL(request.url);
	if (request.method !== 'GET' || url.origin !== origin || url.pathname.startsWith('/api/')) return undefined;
	if (request.mode === 'navigate') return latestPage(request, open);
	return files.has(url.pathname) ? keptFile(request, url.pathname, open) : undefined;
}

/** The page from the home, so that an update shows at once, or else the kept one. */
async function latestPage(request: Pick<Request, 'url'>, open: () => Promise<Pick<Cache, 'match'>>) {
	const page = fetch(request as Request);
	const late = new Promise<undefined>((resolve) => setTimeout(resolve, PATIENCE_MS));
	const answer = await Promise.race([page, late]).catch(() => undefined);
	if (answer?.ok) return answer;
	return (await (await open()).match(PAGE)) ?? answer ?? page;
}

async function keptFile(request: Pick<Request, 'url'>, path: string, open: () => Promise<Pick<Cache, 'match'>>) {
	return (await (await open()).match(path)) ?? fetch(request as Request);
}
