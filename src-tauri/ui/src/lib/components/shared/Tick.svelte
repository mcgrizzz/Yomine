<script lang="ts">
	let {
		label,
		on,
		of,
		disabled = false,
		onchange
	}: {
		label: string;
		on: number;
		of: number;
		disabled?: boolean;
		onchange: (on: boolean, shift: boolean) => void;
	} = $props();

	// The click comes before the change event, which doesn't say which keys were held.
	let shift = false;
</script>

<input
	type="checkbox"
	aria-label={label}
	title={label}
	disabled={disabled || of === 0}
	checked={of > 0 && on === of}
	indeterminate={on > 0 && on < of}
	onmousedown={(e) => e.shiftKey && e.preventDefault()}
	onclick={(e) => (shift = e.shiftKey)}
	onchange={(e) => onchange(e.currentTarget.checked, shift)}
/>
