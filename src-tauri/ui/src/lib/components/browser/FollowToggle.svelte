<script lang="ts">
	import { setAsbplayerFollowActiveTab, setAsbplayerFollowNewMedia, settings } from '$lib/stores';

	let { what = 'tab' }: { what?: 'tab' | 'new' } = $props();

	const isTab = $derived(what === 'tab');
</script>

<label
	class="toggle-switch"
	title={isTab
		? "Loads the active tab's video when it has subtitles, so cards get their audio and screenshot from the video you see."
		: 'Loads each new video asbplayer picks up, such as the next episode.'}
>
	<input
		type="checkbox"
		role="switch"
		checked={isTab
			? ($settings?.asbplayer_follow_active_tab ?? true)
			: ($settings?.asbplayer_follow_new_media ?? false)}
		onchange={({ currentTarget: { checked } }) =>
			void (isTab ? setAsbplayerFollowActiveTab : setAsbplayerFollowNewMedia)(checked)}
	/>
	{isTab ? 'Follow active tab' : 'Follow new videos'}
</label>
