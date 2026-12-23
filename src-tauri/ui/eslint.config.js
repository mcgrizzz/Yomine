import svelte from 'eslint-plugin-svelte';
import ts from 'typescript-eslint';

// Only rules that find real mistakes. svelte-check does the types, Prettier the layout.
export default [
	{ ignores: ['build', '.svelte-kit', 'static'] },
	{ linterOptions: { reportUnusedDisableDirectives: 'error' } },
	...svelte.configs.base,
	{
		files: ['**/*.ts', '**/*.svelte'],
		plugins: { '@typescript-eslint': ts.plugin },
		languageOptions: {
			parserOptions: {
				projectService: true,
				extraFileExtensions: ['.svelte'],
				tsconfigRootDir: import.meta.dirname
			}
		},
		rules: {
			// A failed command would vanish. Await it, or mark it with `void` if it handles
			// its own errors.
			'@typescript-eslint/no-floating-promises': 'error',
			'no-debugger': 'error'
		}
	},
	{ files: ['**/*.ts'], languageOptions: { parser: ts.parser } },
	{ files: ['**/*.svelte'], languageOptions: { parserOptions: { parser: ts.parser } } }
];
