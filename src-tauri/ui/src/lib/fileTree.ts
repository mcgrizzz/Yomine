export interface TreeNode {
	id: string;
	name: string;
	path: string | null;
	children: TreeNode[];
}

function splitPath(p: string): string[] {
	return p.split(/[/\\]/).filter((s) => s.length > 0);
}

function commonAncestorDepth(parts: string[][]): number {
	if (parts.length === 0) return 0;
	const first = parts[0];
	let depth = 0;
	while (depth < first.length && parts.every((p) => p[depth] === first[depth])) {
		depth++;
	}
	return depth;
}

export function buildFileTree(paths: string[]): TreeNode[] {
	if (paths.length === 0) return [];

	const parts = paths.map(splitPath);
	const trim = commonAncestorDepth(parts);
	const display = Math.min(trim, Math.max(0, (parts[0]?.length ?? 1) - 1));

	const roots: TreeNode[] = [];

	paths.forEach((full, idx) => {
		const visible = parts[idx].slice(display);
		let level = roots;
		let prefix = '';
		visible.forEach((segment, i) => {
			const isLeaf = i === visible.length - 1;
			prefix = prefix ? `${prefix}/${segment}` : segment;
			if (isLeaf) {
				level.push({ id: full, name: segment, path: full, children: [] });
			} else {
				let dir = level.find((n) => n.path === null && n.name === segment);
				if (!dir) {
					dir = { id: `dir:${prefix}`, name: segment, path: null, children: [] };
					level.push(dir);
				}
				level = dir.children;
			}
		});
	});

	sortNodes(roots);
	return roots;
}

function sortNodes(nodes: TreeNode[]): void {
	nodes.sort((a, b) => {
		if ((a.path === null) !== (b.path === null)) return a.path === null ? -1 : 1;
		return a.name.localeCompare(b.name);
	});
	for (const n of nodes) sortNodes(n.children);
}

export function collectChecked(node: TreeNode, pred: (path: string) => boolean): string[] {
	const out: string[] = [];
	const walk = (n: TreeNode) => {
		if (n.path) {
			if (pred(n.path)) out.push(n.path);
		} else {
			n.children.forEach(walk);
		}
	};
	walk(node);
	return out;
}
