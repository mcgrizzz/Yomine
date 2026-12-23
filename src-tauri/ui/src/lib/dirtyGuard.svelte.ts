export function dirtyGuard(isDirty: () => boolean, close: () => void) {
	let armed = $state(false);
	return {
		get armed() {
			return armed;
		},
		disarm: () => (armed = false),
		request: () => {
			if (isDirty() && !armed) {
				armed = true;
				return;
			}
			armed = false;
			close();
		}
	};
}
