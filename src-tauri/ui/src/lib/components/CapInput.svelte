<script lang="ts">
	let {
		label,
		value,
		fallback,
		onchange
	}: {
		label: string;
		value: number | null;
		fallback: number;
		onchange: (value: number | null) => void;
	} = $props();

	function commit(input: HTMLInputElement) {
		const n = Math.round(input.valueAsNumber);
		if (n >= 1) onchange(n);
		else input.value = String(value ?? '');
	}
</script>

<span>
	<input
		type="number"
		min="1"
		aria-label={label}
		disabled={value === null}
		value={value ?? ''}
		onchange={(e) => commit(e.currentTarget)}
	/>
	<label>
		<input
			type="checkbox"
			checked={value === null}
			onchange={(e) => onchange(e.currentTarget.checked ? null : fallback)}
		/>
		No cap
	</label>
</span>

<style>
	span,
	label {
		display: inline-flex;
		align-items: center;
		gap: 0.5rem;
		white-space: nowrap;
	}
	label {
		gap: 0.3rem;
		font-size: 0.85rem;
		color: var(--text-muted);
		cursor: pointer;
	}
	input[type='number'] {
		width: 4.25rem;
		padding: 0.15rem 0.4rem;
	}
	input[type='number']:disabled {
		opacity: 0.5;
	}
</style>
