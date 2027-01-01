import type { AutoMine, BatchItem, PoolMine, PoolPickMode } from './ipc';
import type { HarvestVideo } from './library';
import { plural } from './plural';
import { poolCards, type PoolPick } from './pool';

export interface HarvestRules {
	mode: PoolPickMode;
	perVideo: number | null;
	max: number | null;
	skip: number | null;
}

/** Rules as chosen: until `perVideo` is, it follows Scoring's own limit. */
export type RuleChoices = Omit<HarvestRules, 'perVideo'> & { perVideo?: number | null };

export const scoringLimit = (prefs: AutoMine): number | null =>
	prefs.stop === 'count' ? prefs.limit : prefs.max_cards;

export const rulesFrom = (choices: RuleChoices, prefs: AutoMine): HarvestRules => ({
	...choices,
	perVideo: choices.perVideo === undefined ? scoringLimit(prefs) : choices.perVideo
});

export const choicesFrom = (
	rules: HarvestRules,
	shown: HarvestRules,
	perVideo: RuleChoices['perVideo']
): RuleChoices => ({
	...rules,
	perVideo: rules.perVideo === shown.perVideo ? perVideo : rules.perVideo
});

export const savedChoices = (pool: PoolMine): Omit<RuleChoices, 'perVideo'> => ({
	mode: pool.pick_mode,
	max: pool.max_cards,
	skip: pool.skip_mined_cards
});

export const withRules = (pool: PoolMine, rules: HarvestRules): PoolMine => ({
	...pool,
	pick_mode: rules.mode,
	max_cards: rules.max,
	skip_mined_cards: rules.skip
});

const lower = (a: number | null, b: number | null): number | null =>
	a === null || b === null ? (a ?? b) : Math.min(a, b);

export const singleCap = (rules: HarvestRules): number | null => lower(rules.perVideo, rules.max);

/** Caps the only video at `cards`, raising the cap in all when it would get in the way. */
export const withSingleCap = (rules: HarvestRules, cards: number | null): HarvestRules => ({
	...rules,
	perVideo: cards,
	max: rules.max === null || cards === null ? null : Math.max(rules.max, cards)
});

export function describeRules(rules: HarvestRules, videos: number): string {
	const several = videos > 1;
	const max = several ? rules.max : singleCap(rules);
	const perVideo = several ? rules.perVideo : null;
	const limit =
		max !== null
			? `up to ${plural(max, 'card')}${perVideo !== null ? `, ${perVideo} per video` : ''}`
			: perVideo !== null
				? `up to ${plural(perVideo, 'card')} per video`
				: 'no card limit';
	const text = [
		several && (rules.mode === 'pool' ? 'best of all videos' : 'best of each video'),
		limit,
		rules.skip === null ? 'includes mined videos' : `skips videos with ${rules.skip}+ cards`
	]
		.filter(Boolean)
		.join(' · ');
	return text[0].toUpperCase() + text.slice(1);
}

export const mostCards = (videos: number, rules: HarvestRules): number =>
	poolCards(videos, rules.perVideo, rules.max);

export function harvestLabel(videos: HarvestVideo[]): string {
	const shows = new Set(videos.map((v) => v.show)).size;
	if (videos.length === 1) return `${videos[0].showTitle} · ${videos[0].label}`;
	return `${shows === 1 ? videos[0].showTitle : `${shows} shows`} · ${videos.length} videos`;
}

export interface FeedCard {
	id: string;
	path: string;
	item: BatchItem;
	at: number;
	preview: string | null;
}

export function untouched(picks: PoolPick[], feed: FeedCard[]): PoolPick[] {
	const handled = new Set(feed.map((c) => c.item.key));
	return picks.filter((p) => !handled.has(p.item.key));
}
