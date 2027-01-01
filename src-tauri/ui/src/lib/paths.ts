export const pathKey = (path: string): string => path.replace(/\\/g, '/').replace(/\/+$/, '');

export function within(path: string, folder: string): boolean {
	const [inner, outer] = [pathKey(path), pathKey(folder)];
	return inner === outer || inner.startsWith(`${outer}/`);
}

export const baseName = (path: string): string => pathKey(path).split('/').pop() || path;

export const folderOf = (path: string): string => pathKey(path).split('/').slice(0, -1).join('/');

const SUBTITLE_EXTENSIONS = ['srt', 'ass', 'ssa'];
const BOOK_EXTENSIONS = ['txt', 'epub'];
const VIDEO_EXTENSIONS = ['mkv', 'mp4', 'avi', 'webm', 'mov', 'm4v', 'ts'];
const extensionOf = (path: string) =>
	baseName(path)
		.match(/\.([^.]+)$/)?.[1]
		.toLowerCase() ?? '';

export const isVideoPath = (path: string): boolean => VIDEO_EXTENSIONS.includes(extensionOf(path));
export const isBookPath = (path: string): boolean => BOOK_EXTENSIONS.includes(extensionOf(path));
export const isSupportedPath = (path: string): boolean =>
	SUBTITLE_EXTENSIONS.includes(extensionOf(path)) || isBookPath(path) || isVideoPath(path);
