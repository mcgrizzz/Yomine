<script lang="ts">
	import { showSetupBanner, openSetupModal } from '$lib/stores';
</script>

{#if $showSetupBanner}
	<button class="banner" onclick={openSetupModal}>
		Setup incomplete. Click to view the setup checklist
	</button>
{/if}

<style>
	.banner {
		display: block;
		width: 100%;
		padding: 0.35rem 1rem;
		border: none;
		border-radius: 0;
		background: var(--warning);
		color: var(--bg);
		font-size: 0.875rem;
		text-align: center;
		cursor: pointer;
	}
	.banner:hover {
		background: color-mix(in srgb, var(--warning) 90%, var(--text));
	}
</style>
