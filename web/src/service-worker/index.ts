import { assets, immutable } from '$app/manifest';
import { version } from '$app/env';
import { self } from '$app/service-worker';
import { answerTo, PAGE } from '../lib/offline';

const NAME = `home-${version}`;
const files = new Set([...immutable, ...assets].map(({ path }) => new URL(path, self.location.origin).pathname));

self.addEventListener('install', (event) => {
	async function keepFiles() {
		const cache = await caches.open(NAME);
		await cache.addAll([PAGE, ...files].map((path) => new Request(path, { cache: 'reload' })));
		await self.skipWaiting();
	}
	event.waitUntil(keepFiles());
});

self.addEventListener('activate', (event) => {
	async function forgetOlderVersions() {
		const names = await caches.keys();
		await Promise.all(names.filter((name) => name !== NAME).map((name) => caches.delete(name)));
		await self.clients.claim();
	}
	event.waitUntil(forgetOlderVersions());
});

self.addEventListener('fetch', (event) => {
	const answer = answerTo(event.request, self.location.origin, files, () => caches.open(NAME));
	if (answer) event.respondWith(answer);
});
