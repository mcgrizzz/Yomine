<script lang="ts">
	const saved = async (): Promise<boolean> => true;
	const items = new Map<string, string>();

	// eslint-disable-next-line @typescript-eslint/no-floating-promises -- must be reported
	saved();
	// @ts-expect-error -- strict null checks must reject this
	items.get('key').trim();
</script>
