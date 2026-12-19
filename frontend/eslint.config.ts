import antfu from '@antfu/eslint-config'

export default antfu({
  type: 'app',
  ignores: ['dist/**', 'src/vendor/fingerprint-core.js'],
  stylistic: { indent: 2, quotes: 'single' },
  formatters: { css: true, html: true },
  typescript: true,
  test: false,
  vue: { a11y: true },
})
