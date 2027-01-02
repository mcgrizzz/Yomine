<script lang="ts">
	import AutoLedger from './AutoLedger.svelte';
	import AutoModeControl from './AutoModeControl.svelte';
	import MinedBeforeDialog from './MinedBeforeDialog.svelte';
	import AutoWaiting from './AutoWaiting.svelte';
	import { plural } from '$lib/plural';
	import {
		autoAvailable,
		autoCountdown,
		autoLedger,
		autoMineBlocked,
		autoMinedBefore,
		autoMode,
		autoReview,
		autoSkipped,
		checkingPicks,
		fileResult,
		freqFilter,
		jlptEnabled,
		miningMode,
		playerBusy,
		posEnabled,
		processAnyway,
		reviewDialogOpen,
		selectedTerms,
		selectPicks,
		settings
	} from '$lib/stores';

	const waiting = $derived(
		$autoMode !== 'off' &&
			$autoCountdown === null &&
			$autoReview === null &&
			!$playerBusy &&
			$fileResult !== null
	);
	let ledgerOpen = $state(false);
	const skipped = $derived(
		$autoMode !== 'off' &&
			$autoCountdown === null &&
			$autoSkipped !== null &&
			$autoSkipped === $fileResult?.batch_source.fingerprint
	);
	const minedBefore = $derived(
		$autoMode !== 'off' && $autoCountdown === null && $autoMinedBefore !== null
			? $autoMinedBefore === $fileResult?.batch_source.fingerprint && $fileResult.mined_before
			: null
	);
	const waitingPicks = $derived($autoReview?.keys.filter((k) => $selectedTerms.has(k)).length ?? 0);

	const pickedFrom = $derived(
		JSON.stringify([
			$fileResult?.batch_source.fingerprint,
			$settings?.auto_mine,
			$posEnabled,
			$freqFilter,
			$jlptEnabled
		])
	);
	let emptyFor = $state<string | null>(null);
	async function pickNow() {
		const result = await selectPicks();
		emptyFor = result?.picks.length === 0 ? pickedFrom : null;
	}
</script>

<div class="row">
	{#if $autoReview !== null && !$reviewDialogOpen}
		<button
			class="btn-primary"
			disabled={$checkingPicks}
			title={$checkingPicks
				? 'Checking the picks in Yomitan…'
				: "Auto mode's picks for this video are selected and waiting for you to check them"}
			onclick={() => reviewDialogOpen.set(true)}
		>
			Review {plural(waitingPicks, 'pick')}
		</button>
	{:else if $fileResult !== null}
		{#if emptyFor === pickedFrom}<span class="hint" role="status">Nothing to pick in this file</span
			>{/if}
		<button
			class="btn-secondary"
			disabled={$playerBusy}
			title="Select what auto mode would pick from this file. Mining stays manual."
			onclick={() => void pickNow()}
		>
			Select picks
		</button>
	{/if}
	{#if $miningMode === 'asbplayer' && ($autoAvailable || $autoMode !== 'off')}
		<div class="wrap">
			{#if waiting}
				<button
					class="status"
					aria-expanded={ledgerOpen}
					title="Videos auto mode processed this session"
					onclick={() => (ledgerOpen = !ledgerOpen)}
				>
					<AutoWaiting />
					{#if $autoLedger.length > 0}<span class="mined">✓ {$autoLedger.length}</span>{/if}
				</button>
			{/if}
			<AutoModeControl />
			{#if ledgerOpen && waiting}
				<div class="pop-surface card ledger-panel">
					<strong>Auto mode this session</strong>
					<AutoLedger />
				</div>
			{:else if $autoCountdown !== null}
				<div class="pop-surface card" role="status">
					{#key $autoCountdown}<span class="secs">{$autoCountdown}</span>{/key}
					<span class="count-text">
						<strong>Mining this video</strong>
						<span>Pick Off or Review to stop</span>
					</span>
				</div>
			{:else if skipped}
				<div class="pop-surface card" role="status">
					<span class="count-text">
						<strong>Already mined this video</strong>
						{#if $autoMineBlocked}<span>{$autoMineBlocked}</span>{/if}
						<span class="actions">
							<button
								class="btn-link"
								disabled={$playerBusy || $autoMineBlocked !== null}
								onclick={() => void processAnyway()}
								>{$autoMode === 'review' ? 'Review anyway' : 'Mine anyway'}</button
							>
							<button class="btn-link" onclick={() => autoSkipped.set(null)}>Dismiss</button>
						</span>
					</span>
				</div>
			{/if}
		</div>
	{/if}
</div>

{#if minedBefore}
	<MinedBeforeDialog found={minedBefore} />
{/if}

<style>
	.row {
		display: flex;
		align-items: center;
		justify-content: flex-end;
		gap: 0.5rem;
	}
	.wrap {
		position: relative;
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		gap: 0.3rem;
	}
	.status {
		display: inline-flex;
		align-items: center;
		gap: 0.6rem;
		padding: 0;
		background: none;
		border: none;
		cursor: pointer;
	}
	.mined {
		font-size: 0.8rem;
		color: var(--success);
	}
	.card {
		position: absolute;
		top: calc(100% + 0.5rem);
		right: 0;
		z-index: var(--z-toast);
		display: flex;
		align-items: center;
		gap: 0.7rem;
		width: 15.5rem;
		padding: 0.6rem 0.8rem;
	}
	.card.ledger-panel {
		display: grid;
		gap: 0.4rem;
		width: 20rem;
		font-size: 0.85rem;
	}
	.secs {
		font-size: 1.8rem;
		font-weight: 700;
		line-height: 1;
		color: var(--accent-text);
		font-variant-numeric: tabular-nums;
		animation: tick 0.35s ease-out;
	}
	.count-text {
		display: grid;
		font-size: 0.8rem;
		color: var(--text-muted);
	}
	.actions {
		display: flex;
		gap: 0.8rem;
		margin-top: 0.2rem;
	}
	.actions .btn-link {
		font-size: 0.8rem;
	}
	.count-text strong {
		color: var(--text);
		font-size: 0.85rem;
	}
	@keyframes tick {
		from {
			transform: scale(1.4);
			opacity: 0.4;
		}
	}
</style>
