const test = require('node:test')
const assert = require('node:assert/strict')
const vm = require('node:vm')
const source = require('node:fs').readFileSync(require.resolve('../ui/theme.js'), 'utf8')

for (const dark of [true, false]) {
  test('follow system until manual toggle, initial dark = ' + dark, () => {
    const media = new EventTarget()
    media.matches = dark
    const nativeThemes = []
    const window = {
      matchMedia(query) {
        assert.equal(query, '(prefers-color-scheme: dark)')
        return media
      },
      __TAURI__: {window: {getCurrentWindow: () => ({
        async setTheme(theme) { nativeThemes.push(theme) }
      })}}
    }
    const button = {setAttribute(key, value) { this[key] = value }}
    const document = new EventTarget()
    document.documentElement = {dataset: {}}
    document.getElementById = id => id === 'theme' && button
    const initial = dark ? 'dark' : 'light'
    const opposite = dark ? 'light' : 'dark'
    const current = () => document.documentElement.dataset.theme
    vm.runInNewContext(source, {window, document})
    assert.equal(current(), initial)
    document.dispatchEvent(new Event('DOMContentLoaded'))
    assert.equal(button['aria-label'], dark ? '切换到浅色模式' : '切换到深色模式')
    media.matches = !dark
    media.dispatchEvent(new Event('change'))
    assert.equal(current(), opposite)
    button.onclick()
    assert.equal(current(), initial)
    media.matches = dark
    media.dispatchEvent(new Event('change'))
    media.matches = !dark
    media.dispatchEvent(new Event('change'))
    assert.equal(current(), initial)
    button.onclick()
    assert.equal(current(), opposite)
    assert.deepEqual(nativeThemes, [initial, opposite])
  })
}
