<script lang="ts">
	import type { BackupStatus } from './api';

	let { status }: { status: BackupStatus | undefined } = $props();
</script>

<section class="panel" aria-labelledby="backups-title">
	<h2 id="backups-title">Backups</h2>
	{#if status?.drive}
		<p class="muted">Every night at 03:00, the home is backed up to the USB drive.</p>
		{#if status.lastFailure}
			<p class="failure" role="alert">The last nightly backup failed: {status.lastFailure.reason}</p>
		{/if}
		<p>{status.lastGood ? `Last backup: ${status.lastGood}.` : 'No backup yet.'}</p>
	{:else}
		<p class="muted">
			Nightly backups are not set up yet: the installation guide says how to keep them on a USB drive.
		</p>
	{/if}
	<a href="/api/backups/download" download>Download a backup now</a>
</section>

<style>
	section {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 1rem;
	}
	p {
		margin: 0;
		font-size: 0.9375rem;
	}
	.failure {
		color: var(--danger);
	}
</style>
