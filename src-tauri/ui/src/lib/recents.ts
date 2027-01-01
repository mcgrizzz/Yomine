import type { MiningMode, RecentFileEntry } from './ipc';

export const recentKey = (entry: RecentFileEntry): string =>
	`${entry.mode ?? 'book'}:${entry.file_path}`;

/** Leaves out copies of a file at other paths, given entries with the one opened last first. */
export function withoutCopies(entries: RecentFileEntry[]): RecentFileEntry[] {
	const seen = new Set<string>();
	return entries.filter(({ fingerprint, mode }) => {
		const key = `${mode}:${fingerprint}`;
		if (fingerprint && seen.has(key)) return false;
		seen.add(key);
		return true;
	});
}

export const modeLabel = (mode: MiningMode): string => (mode === 'local' ? 'Local' : 'asbplayer');

export const filename = (path: string): string => path.split(/[\\/]/).pop() ?? path;

export function fileIcon(path: string): string {
	switch (path.split('.').pop()?.toLowerCase()) {
		case 'epub':
			return '📖';
		case 'srt':
		case 'ass':
		case 'ssa':
		case 'mkv':
		case 'mp4':
		case 'avi':
		case 'webm':
		case 'mov':
		case 'm4v':
		case 'ts':
			return '🎬';
		default:
			return '📄';
	}
}

export function formatTermCount(n: number | null): string {
	if (n === null) return 'Unknown terms';
	return n === 1 ? '1 term' : `${n} terms`;
}

export function formatFileSize(bytes: number | null): string {
	if (bytes === null) return 'Unknown';
	if (bytes < 1024) return `${bytes} B`;
	if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
	return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function formatOpened(iso: string | null): string {
	if (iso === null) return 'Harvested, not opened';
	const d = new Date(iso);
	const day = (date: Date) => new Date(date.getFullYear(), date.getMonth(), date.getDate());
	const days = Math.round((day(new Date()).getTime() - day(d).getTime()) / 86_400_000);
	const time = d.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
	if (days === 0) return `Today, ${time}`;
	if (days === 1) return `Yesterday, ${time}`;
	const sameYear = d.getFullYear() === new Date().getFullYear();
	return d.toLocaleDateString([], {
		month: 'short',
		day: 'numeric',
		year: sameYear ? undefined : 'numeric'
	});
}
