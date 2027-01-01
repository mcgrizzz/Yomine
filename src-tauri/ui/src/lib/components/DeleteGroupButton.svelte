<script lang="ts">
	import ConfirmButton from './ConfirmButton.svelte';

	let props: { class: string; armedClass: string; onconfirm: () => void } = $props();
</script>

<ConfirmButton
	{...props}
	title="Deletes only the group. Everything in it stays in the Library."
	confirm="Delete this group?">Delete group</ConfirmButton
>
