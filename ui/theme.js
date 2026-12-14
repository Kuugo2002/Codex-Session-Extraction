const systemTheme = window.matchMedia('(prefers-color-scheme: dark)')
const rootElement = document.documentElement

function followSystem() {
  rootElement.dataset.theme = systemTheme.matches ? 'dark' : 'light'
}

followSystem()
document.addEventListener('DOMContentLoaded', () => {
  const button = document.getElementById('theme')
  function updateLabel() {
    button.title = rootElement.dataset.theme === 'dark' ? '切换到浅色模式' : '切换到深色模式'
    button.setAttribute('aria-label', button.title)
  }
  function syncTheme() {
    followSystem()
    updateLabel()
  }
  syncTheme()
  systemTheme.addEventListener('change', syncTheme)
  button.onclick = () => {
    systemTheme.removeEventListener('change', syncTheme)
    const next = rootElement.dataset.theme === 'dark' ? 'light' : 'dark'
    rootElement.dataset.theme = next
    updateLabel()
    window.__TAURI__?.window.getCurrentWindow().setTheme(next).catch(console.error)
  }
})
