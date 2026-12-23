// Mistakes the tools must catch. If a setting switches a rule off, the comment that expects
// it is reported as unused, and the check fails.

const saved = async (): Promise<boolean> => true;

export function mistakes(items: Map<string, string>): void {
	// eslint-disable-next-line @typescript-eslint/no-floating-promises -- must be reported
	saved();
	// @ts-expect-error -- strict null checks must reject this
	items.get('key').trim();
}
