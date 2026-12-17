import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vitest/config';

export default defineConfig({
	plugins: [sveltekit({ adapter: adapter({ fallback: 'index.html' }) })],
	server: {
		proxy: { '/api': { target: 'http://127.0.0.1:8080', ws: true } }
	},
	// Vitest would otherwise load the server build of Svelte.
	resolve: process.env.VITEST ? { conditions: ['browser'] } : undefined,
	test: { environment: 'jsdom', include: ['src/**/*.test.ts'] }
});
