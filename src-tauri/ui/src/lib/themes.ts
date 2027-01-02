import type { SettingsData, UserTheme } from '$lib/ipc';

export const TOKENS = [
	'bg-deep',
	'bg-panel',
	'bg',
	'bg-raised',
	'bg-hover',
	'text',
	'text-muted',
	'selection',
	'border',
	'border-control',
	'accent',
	'term',
	'link',
	'info',
	'success',
	'warning',
	'danger',
	'status-ok',
	'status-warn',
	'status-error',
	'status-busy',
	'status-off',
	'know-unknown',
	'know-new',
	'know-young',
	'know-mature',
	'comp-low',
	'comp-mid',
	'comp-high'
] as const;

export type TokenName = (typeof TOKENS)[number];
export type ThemeColors = Record<TokenName, string>;

export interface Theme {
	id: string;
	label: string;
	dark: boolean;
	colors: ThemeColors;
}

export const TOKEN_GROUPS: { label: string; tokens: TokenName[] }[] = [
	{ label: 'Surfaces', tokens: ['bg-deep', 'bg-panel', 'bg', 'bg-raised', 'bg-hover'] },
	{ label: 'Text', tokens: ['text', 'text-muted', 'selection', 'border', 'border-control'] },
	{ label: 'Accents', tokens: ['accent', 'term', 'link', 'info', 'success', 'warning', 'danger'] },
	{
		label: 'Status dots',
		tokens: ['status-ok', 'status-warn', 'status-error', 'status-busy', 'status-off']
	},
	{ label: 'Anki states', tokens: ['know-unknown', 'know-new', 'know-young', 'know-mature'] },
	{ label: 'Comprehension', tokens: ['comp-low', 'comp-mid', 'comp-high'] }
];

interface ThemeFile {
	id: string;
	label: string;
	dark: boolean;
	colors: Record<string, string>;
}

const loaded = Object.values(
	import.meta.glob('./themes/*.json', { eager: true }) as Record<string, { default: ThemeFile }>
).map((m) => m.default);

const defaultColors = (dark: boolean): ThemeColors =>
	loaded.find((t) => t.id === (dark ? 'dracula' : 'paper'))!.colors as ThemeColors;

export function mergeColors(dark: boolean, colors: Record<string, string>): ThemeColors {
	const merged = { ...defaultColors(dark) };
	for (const token of TOKENS) if (colors[token] !== undefined) merged[token] = colors[token];
	return merged;
}

const completeTheme = (t: ThemeFile): Theme => ({
	id: t.id,
	label: t.label,
	dark: t.dark,
	colors: mergeColors(t.dark, t.colors)
});

const builtinGroup = (dark: boolean, pinned: string): Theme[] =>
	loaded
		.filter((t) => t.dark === dark)
		.sort((a, b) => (a.id === pinned ? -1 : b.id === pinned ? 1 : a.label.localeCompare(b.label)))
		.map(completeTheme);

export const BUILTIN_THEMES: Theme[] = [
	...builtinGroup(true, 'dracula'),
	...builtinGroup(false, 'paper')
];

export const userThemeId = (name: string) => `user:${name}`;

export function themeFromUser(u: UserTheme): Theme {
	return completeTheme({ id: userThemeId(u.name), label: u.name, dark: u.dark, colors: u.colors });
}

export function allThemes(user: UserTheme[] | null): Theme[] {
	return [...BUILTIN_THEMES, ...(user ?? []).map(themeFromUser)];
}

export function resolveTheme(s: SettingsData | null, user: UserTheme[] | null): Theme {
	const dark = s?.dark_mode ?? true;
	const id = dark ? s?.theme_dark || 'dracula' : s?.theme_light || 'paper';
	return (
		allThemes(user).find((t) => t.id === id) ??
		BUILTIN_THEMES.find((t) => t.id === (dark ? 'dracula' : 'paper'))!
	);
}

const channels = (hex: string) => [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16));

function luminance(hex: string): number {
	const [r, g, b] = channels(hex)
		.map((v) => v / 255)
		.map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
	return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG contrast ratio of two `#rrggbb` colours. */
export function contrast(a: string, b: string): number {
	const [dark, light] = [luminance(a), luminance(b)].sort((x, y) => x - y);
	return (light + 0.05) / (dark + 0.05);
}

export const textOn = (fill: string): string =>
	contrast('#ffffff', fill) > contrast('#000000', fill) ? '#ffffff' : '#000000';

function mix(from: string, to: string, share: number): string {
	const end = channels(to);
	const mixed = channels(from).map((v, i) => Math.round(v + (end[i] - v) * share));
	return '#' + mixed.map((v) => v.toString(16).padStart(2, '0')).join('');
}

/** `color`, moved toward the theme's text only as far as it takes to read it on the background,
 * with enough to spare for the theme's raised and tinted surfaces. */
export function readable(
	color: string,
	{ text, bg }: Pick<ThemeColors, 'text' | 'bg'>,
	ratio = 5.5
): string {
	const steps = Array.from({ length: 11 }, (_, i) => mix(color, text, i / 10));
	return steps.find((step) => contrast(step, bg) >= ratio) ?? text;
}

export const statusColor = (color: string, { text, 'bg-panel': bg }: ThemeColors): string =>
	readable(color, { text, bg }, 4.5);

export function applyTheme(theme: Theme): void {
	const { colors, dark } = theme;
	const style = document.documentElement.style;
	for (const token of TOKENS) {
		const isStatus = token.startsWith('status-');
		style.setProperty(`--${token}`, isStatus ? statusColor(colors[token], colors) : colors[token]);
	}
	const fill = dark ? colors.accent : mix(colors.accent, '#000000', 0.12);
	style.setProperty('--accent-fill', fill);
	style.setProperty('--on-accent', textOn(fill));
	style.setProperty('--accent-text', readable(colors.accent, colors));
	style.setProperty('--card', colors[dark ? 'bg-deep' : 'bg-raised']);
	style.setProperty('--glow', dark ? '30%' : '12%');
	style.colorScheme = dark ? 'dark' : 'light';
}
