const $ = id => document.getElementById(id)
const invoke = (command, args) => window.__TAURI__.core.invoke(command, args)
const checked = new Set()
const markdown = window.markdownit({html:false, breaks:true})
// Keep previews local and prevent links from replacing the app.
markdown.renderer.rules.image = (tokens, i, options, env, renderer) => {
  const alt = renderer.renderInlineAsText(tokens[i].children, options, env)
  return markdown.utils.escapeHtml(alt ? '[图片：' + alt + ']' : '[图片]')
}
markdown.renderer.rules.link_open = (tokens, i, options, env, renderer) => {
  const token = tokens[i]
  if (!/^https?:\/\//i.test(token.attrGet('href'))) token.attrs = []
  else {
    token.attrSet('target', '_blank')
    token.attrSet('rel', 'noopener noreferrer')
  }
  return renderer.renderToken(tokens, i, options)
}
let rows = [], filtered = [], current = -1, view = 'all', transcript, busy = false, revision = 0
function element(tag, text, cls) {
  const el = document.createElement(tag)
  if (cls) el.className = cls
  if (text != null) el.textContent = text
  return el
}
function report(heading, detail) {
  $('heading').textContent = heading
  $('detail').textContent = detail
  document.querySelector('dialog').showModal()
}
function date(value, full = false) {
  const d = new Date(value)
  if (isNaN(d)) return value
  return full ? d.toLocaleString('zh-CN') : d.toLocaleDateString('zh-CN')
}
function update() {
  for (const {box,indices} of groupBoxes) {
    const count = indices.filter(i=>checked.has(i)).length
    box.checked = count === indices.length
    box.indeterminate = count > 0 && count < indices.length
  }
  const n = filtered.filter(i => checked.has(i)).length
  $('all').checked = n > 0 && n === filtered.length
  $('all').indeterminate = n > 0 && n < filtered.length
  $('all').disabled = busy || !filtered.length
  $('clear').hidden = !checked.size
  $('selection').textContent = checked.size ? '已选 ' + checked.size + ' 条记录' + (checked.size > n ? '（含隐藏项）' : '') : current < 0 ? '未选择会话' : '导出当前记录'
  $('save').disabled = busy || (!checked.size && !transcript)
  for (const id of ['group','fold','refresh','choose','ssh','local','clear','query','progress','timestamps','metadata']) $(id).disabled = busy
  document.querySelectorAll('nav button').forEach(b => b.disabled = busy)
  $('list').inert = busy
}
const expanded = new Set()
const versions = new Map()
const chosen = new Map()
function projectPath(cwd) {
  const path = cwd.replaceAll('\\','/').replace(/^\/\/?\?\//,'')
  return path.replace(/\/+$/, '') || (path ? '/' : '')
}
let groupBoxes = [], groups = []
function groupRows(items, mode, view, q) {
  const buckets = new Map()
  versions.clear()
  items.forEach((s,i) => {
    if (view !== 'all' && s.archived !== (view === 'archive')) return
    if (![s.title,s.cwd,s.id,s.session_id,s.project?.name ?? ""].some(v => v.toLowerCase().includes(q))) return
    // Unknown session IDs stay separate even when titles and directories match.
    const key = mode === 'project' ? (s.project ? 'project:' + s.project.id : projectPath(s.cwd)) : mode === 'session' && s.session_id ? s.session_id : i
    if (!buckets.has(key)) buckets.set(key, [])
    buckets.get(key).push(i)
  })
  return Array.from(buckets, ([key, indices]) => {
    if (mode === 'project') {
      const threads = new Map()
      for (const i of indices) {
        const id = items[i].id || i
        if (!threads.has(id)) threads.set(id, [])
        threads.get(id).push(i)
      }
      indices = Array.from(threads.values(), records => {
        const active = records.find(i => chosen.get(i) === i) ?? records[0]
        if (records.length > 1) versions.set(active,records)
        return active
      })
    }
    const main = indices.find(i => items[i].id === key) ?? indices[0]
    const title = mode === 'project' ? (items[main].project?.name || key.split(/[\\/]/).filter(Boolean).pop() || key || '无项目') : items[main].title
    return {key, indices, title, grouped: mode === 'project' || indices.length > 1}
  })
}
function makeRow(i, label) {
    const s = rows[i]
    const row = element('div', null, 'row')
    row.classList.toggle('current', i === current)
    const box = element('input')
    box.type = 'checkbox'
    box.checked = checked.has(i)
    box.setAttribute('aria-label','选择 ' + s.title)
    box.onchange = () => { box.checked ? checked.add(i) : checked.delete(i); update() }
    const button = element('button')
    button.title = s.title
    const sub = element('small')
    const records = versions.get(i)
    sub.append(element('time',date(s.updated*1000)), (s.archived ? '归档 · ' : '') + (label ?? (s.project?.name || projectPath(s.cwd).split('/').pop() || '无项目')))
    button.append(element('strong',s.title),sub)
    button.onclick = () => { select(i); document.querySelector('.current')?.classList.remove('current'); row.classList.add('current') }
    row.append(box,button)
    if (records) {
      const picker = element('select',null,'versions')
      picker.setAttribute('aria-label','切换记录 ' + s.title)
      picker.title = '同一对话有多份日志，按修改时间从新到旧排列'
      for (const [n,index] of records.entries()) {
        const option = element('option',(n+1) + '/' + records.length + ' · ' + date(rows[index].updated*1000,true) + (rows[index].archived ? ' · 归档' : ''))
        option.value = String(index)
        option.selected = index === i
        picker.append(option)
      }
      picker.onchange = () => {
        const next = Number(picker.value)
        for (const index of records) chosen.delete(index)
        chosen.set(next,next)
        if (checked.delete(i)) checked.add(next)
        select(next)
        renderList()
      }
      row.append(picker)
    }

    return row
}
function renderList(reveal = false) {
  const q = $('query').value.trim().toLowerCase()
  const mode = $('group').value
  groups = groupRows(rows, mode, view, q)
  filtered = groups.flatMap(g => g.indices)
  const nodes = []
  groupBoxes = []
  for (const {key,indices,title,grouped} of groups) {
    if (!grouped) { nodes.push(makeRow(indices[0])); continue }
    if (reveal && (mode === 'project' || q || indices.includes(current < 0 ? filtered[0] : current))) expanded.add(key)
    const head = element('div',null,'group-head')
    const box = element('input')
    box.type = 'checkbox'
    box.setAttribute('aria-label','选择整组 ' + title)
    box.onchange = () => {
      for (const i of indices) box.checked ? checked.add(i) : checked.delete(i)
      renderList()
    }
    groupBoxes.push({box,indices})
    const button = element('button')
    button.title = title + '\n' + (mode === 'project' ? rows[indices[0]].cwd : key)
    button.setAttribute('aria-expanded',String(expanded.has(key)))
    button.append(element('span',title,'ellipsis'),element('small',indices.length))
    button.onclick = () => {
      expanded.has(key) ? expanded.delete(key) : expanded.add(key)
      renderList()
    }
    head.append(box,button)
    nodes.push(head)
    if (expanded.has(key)) {
      const children = element('div',null,'nested')
      indices.forEach((i,n) => {
        const s = rows[i]
        const label = mode === 'project' ? (versions.has(i) ? '切换记录' : '') : (s.id === key ? '主会话' : '子会话') + ' · ' + (n+1)
        children.append(makeRow(i,label))
      })
      nodes.push(children)
    }
  }
  const collapsible = groups.filter(g=>g.grouped)
  $('fold').hidden = !collapsible.length
  $('fold').textContent = collapsible.every(g=>expanded.has(g.key)) ? '全部收起' : '全部展开'
  $('count').textContent = (mode === 'session' ? groups.length + ' 个会话 · ' : mode === 'project' ? groups.length + ' 个项目 · ' : '') + filtered.length + (mode === 'project' ? ' 个对话' : ' 条记录')
  $('list').replaceChildren(...(nodes.length ? nodes : [element('div','没有匹配的会话','empty')]))
  update()
}
$('fold').onclick = () => {
  const open = groups.some(g=>g.grouped && !expanded.has(g.key))
  for (const g of groups) if (g.grouped) open ? expanded.add(g.key) : expanded.delete(g.key)
  renderList()
}
$('group').onchange = () => { expanded.clear(); filter() }

function filter() {
  renderList(true)
  if (!filtered.includes(current)) { select(filtered[0] ?? -1); renderList(true) }
  $('list').scrollTop = 0
}
function show() {
  if (!transcript) return
  const nodes = []
  if (transcript.skipped) nodes.push(element('div','已跳过 ' + transcript.skipped + ' 行无效记录','empty'))
  for (const m of transcript.messages) {
    if (m.progress && !$('progress').checked) continue
    const user = m.role === 'user'
    const article = element('article',null,m.role)
    const by = element('div',null,'by')
    by.append(element('span',user ? '我' : '>_', 'avatar'),user ? '用户' : m.progress ? 'Codex · 过程' : 'Codex')
    if ($('timestamps').checked && m.time) by.append(element('time',date(m.time,true)))
    const body = element('div',null,'markdown')
    body.innerHTML = markdown.render(m.text)
    article.append(by,body)
    nodes.push(article)
  }
  $('messages').replaceChildren(...(nodes.length ? nodes : [element('div','当前选项下没有可显示的消息','empty')]))
}
async function select(index) {
  const token = ++revision
  current = index
  transcript = null
  const s = rows[index]
  $('title').textContent = s?.title || '未选择会话'
  $('meta').textContent = $('meta').title = s ? [s.project?.name,s.cwd,s.id].filter(Boolean).join('  ·  ') : ''
  $('messages').replaceChildren(element('div',s ? '正在读取…' : '请选择会话目录或调整搜索条件','empty'))
  $('messages').scrollTop = 0
  update()
  if (!s) return
  try {
    const data = await invoke('preview',{index})
    if (revision !== token) return
    transcript = data
    show()
  } catch(e) {
    if (revision === token) $('messages').textContent = String(e)
  }
  update()
}
let activeRemote = null
async function scan(mode, remote = null) {
  const target = mode === 'refresh' ? activeRemote : remote
  const previous = $('root').textContent
  if (target) $('root').textContent = '正在读取 ' + target.host + '…'
  busy = true
  update()
  $('refresh').title = '正在扫描…'
  try {
    const data = await invoke('scan',{mode,remote})
    if (!data) return
    activeRemote = target
    $('local').hidden = !target
    rows = data.rows
    $('root').textContent = $('root').title = data.root
    expanded.clear()
    chosen.clear()
    checked.clear()
    current = -1
    $('query').value = ''
    view = 'all'
    document.querySelectorAll('nav button').forEach(b => b.classList.toggle('active',b.dataset.view === view))
    filter()
    if (current === -1) select(-1)
    if (data.failed) report('扫描完成',data.failed + ' 个文件或目录无法读取或识别。')
  } catch(e) {
    if (!rows.length) select(-1)
    $('root').textContent = previous
    if (target) report('无法读取远程会话',String(e) + '\n请检查 SSH 免交互登录、远程 Python 3 和 Codex 目录。')
    else report('无法读取会话目录',String(e) + '\n请使用「选择目录」指定 .codex 或 sessions 文件夹。')
  } finally { busy = false; $('refresh').title = '刷新会话'; update() }
}
$('save').onclick = async () => {
  const indices = checked.size ? [...checked] : [current]
  const options = Object.fromEntries(['timestamps','progress','metadata'].map(k=>[k,$(k).checked]))
  busy = true
  update()
  try {
    const result = await invoke('export',{indices,options})
    if (!result) return
    const {files,errors,skipped} = result
    report('已导出 ' + files.length + ' 个文件' + (errors.length ? '，失败 ' + errors.length + ' 个' : ''),
      [...errors,...(skipped ? ['已跳过 ' + skipped + ' 行无效记录'] : []),...files].join('\n'))
  } catch(e) { report('导出失败',String(e)) }
  finally { busy = false; update() }
}
$('all').onchange = () => {
  for (const i of filtered) $('all').checked ? checked.add(i) : checked.delete(i)
  renderList()
}
$('clear').onclick = () => { checked.clear(); renderList() }
$('query').oninput = filter
$('progress').onchange = $('timestamps').onchange = show
$('choose').onclick = () => scan('choose')
$('local').onclick = () => scan('default')
$('ssh').onclick = async () => {
  $('connection').showModal()
  try {
    const hosts = await invoke('ssh_hosts')
    $('hosts').replaceChildren(...hosts.map(host => element('option',host)))
  } catch {
    $('host').placeholder = '请输入 SSH 别名或 user@host'
  }
}
$('cancel').onclick = () => $('connection').close()
$('connect').onsubmit = event => {
  event.preventDefault()
  const host = $('host').value.trim()
  if (!host) return
  $('connection').close()
  return scan('ssh',{host,directory:$('directory').value.trim()})
}
$('refresh').onclick = () => scan('refresh')
document.querySelectorAll('nav button').forEach(b => b.onclick = () => {
  view = b.dataset.view
  document.querySelector('nav .active').classList.remove('active')
  b.classList.add('active')
  filter()
})
scan('default')
