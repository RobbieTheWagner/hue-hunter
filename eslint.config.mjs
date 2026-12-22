import eslint from '@eslint/js';
import prettier from 'eslint-config-prettier';
import tseslint from 'typescript-eslint';

export default tseslint.config(
  {
    ignores: ['node_modules/', 'target/', 'rust-sampler/', 'tauri-plugin/'],
  },
  eslint.configs.recommended,
  tseslint.configs.recommended,
  prettier
);
