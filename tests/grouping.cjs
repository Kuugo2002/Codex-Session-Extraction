// Run with node --test tests/grouping.cjs. No WebView or local sessions needed.
const test = require('node:test')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const vm = require('node:vm')
const path = require('node:path')
const markdownit = require('../ui/vendor/markdown-it/markdown-it.umd.min.js')

test('grouped selection respects filters and preserves original record indices', async () => {
  const node = () => ({
    value: '', children: [], classList: { toggle() {} },
    append(...items) { this.children.push(...items) },
    replaceChildren(...items) { this.children = items },
    setAttribute() {}
  })
  const controls = {}
  const get = id => controls[id] ??= node()
  get('group').value = 'session'
  const rows = [
    ['child','a','sub',true], ['a','a','main',false],
    ['b','b','main',false], ['','','main',false], ['','','main',false]
  ].map(([id,session_id,title,archived]) => ({id,session_id,title,archived,cwd:'/project',updated:1}))
  let exported, lastScan
  const invoke = async (name,args) => {
    if (name === 'ssh_hosts') return ['lab']
    if (name === 'scan') {
      lastScan = args
      return {rows,root:args.mode === 'ssh' ? 'SSH · lab' : 'demo'}
    }
    if (name === 'preview') return {messages:[
      {role:'user', text:'**提问**'},
      {role:'assistant', text:'# 回复\n\n- 项目\n\n~~~js\n1 < 2\n~~~\n\n|列|\n|---|\n|值|'},
      {role:'assistant', progress:true, text:'<script>alert(1)</script> ![图](https://example.org/a) [链接](https://example.org)'}
    ]}
    if (name === 'export') exported = Array.from(args.indices)
  }
  const archive = {...node(),dataset:{view:'archive'},classList:{remove(){},add(){},toggle(){}}}
  const document = {createElement:node,getElementById:get,querySelectorAll:()=>[archive],querySelector:()=>archive}
  const source = fs.readFileSync(path.join(__dirname,'../ui/app.js'),'utf8')
  await vm.runInNewContext(source,{document,window:{markdownit,__TAURI__:{core:{invoke}}}})
  await new Promise(resolve => setImmediate(resolve))
  const messages = get('messages')
  assert.equal(messages.children.length,2)
  assert.match(messages.children[0].children[1].innerHTML, /<strong>提问<\/strong>/)
  const reply = messages.children[1].children[1].innerHTML
  assert.match(reply, /<h1>回复<\/h1>/)
  assert.match(reply, /<li>项目<\/li>/)
  assert.match(reply, /<pre><code class="language-js">1 &lt; 2/)
  assert.match(reply, /<table>/)
  get('progress').checked = true
  get('progress').onchange()
  const progress = messages.children[2].children[1].innerHTML
  assert.doesNotMatch(progress, /<script|<img/)
  assert.match(progress, /&lt;script&gt;/)
  assert.match(progress, /图片：图/)
  assert.match(progress, /<a href="https:\/\/example.org"/)
  assert.equal(get('count').textContent,'4 个会话 · 5 条记录')
  const header = get('list').children[0]
  assert.equal(header.children[1].children[0].textContent,'main')
  const box = header.children[0]
  box.checked = true
  box.onchange()
  await get('save').onclick()
  assert.deepEqual(exported,[0,1])
  get('clear').onclick()
  get('group').value = 'project'
  get('group').onchange()
  get('query').value = 'main'
  get('query').oninput()
  assert.equal(get('count').textContent,'1 个项目 · 4 个对话')
  const project = get('list').children[0].children[0]
  project.checked = true
  project.onchange()
  await get('save').onclick()
  assert.deepEqual(exported,[1,2,3,4])
  get('fold').onclick()
  assert.equal(get('list').children.length,1)
  get('group').value = 'none'
  get('group').onchange()
  assert.equal(get('list').children.length,4)
  get('clear').onclick()
  get('query').value = ''
  get('group').value = 'project'
  get('group').onchange()
  archive.onclick()
  const archived = get('list').children[0].children[0]
  archived.checked = true
  archived.onchange()
  await get('save').onclick()
  assert.deepEqual(exported,[0])
  assert.equal(get('count').textContent,'1 个项目 · 1 个对话')
  assert.equal(get('list').children.length,2)
  assert.equal(get('list').children[0].children[1].children[0].textContent,'project')

  const html = fs.readFileSync(path.join(__dirname,'../ui/index.html'),'utf8')
  assert.match(html, /option value="project" selected/)
  assert.deepEqual([...html.matchAll(/data-view="(\w+)"/g)].map(m=>m[1]),['recent','archive','all'])
  rows[0].cwd = 'E:/项目/Codex-Session-Extraction'
  rows[1].cwd = rows[2].cwd = rows[3].cwd = 'E:/课程/学术规范与论文写作指导'
  rows[2].id = rows[1].id
  rows[4].cwd = 'E:/课程/工程伦理'
  await get('refresh').onclick()
  assert.equal(get('count').textContent,'3 个项目 · 4 个对话')
  const entries = get('list').children
  assert.equal(entries.length,6)
  assert.deepEqual([entries[1],entries[3],entries[5]].map(el=>el.children.length),[1,2,1])
  assert.deepEqual([entries[0],entries[2],entries[4]].map(el=>el.children[1].children[0].textContent),
    ['Codex-Session-Extraction','学术规范与论文写作指导','工程伦理'])
  const picker = entries[3].children[0].children[2]
  assert.equal(picker.children.length,2)
  picker.value = '2'
  picker.onchange()
  await get('save').onclick()
  assert.deepEqual(exported,[2])
  rows[0].project = {id:'first',name:'自定义名称'}
  rows[1].project = {id:'first',name:'自定义名称'}
  rows[4].project = {id:'second',name:'自定义名称'}
  get('query').value = '自定义名称'
  get('query').oninput()
  assert.equal(get('count').textContent,'2 个项目 · 3 个对话')
  assert.equal(get('list').children[0].children[1].children[0].textContent,'自定义名称')
  get('connection').showModal = get('connection').close = () => {}
  await get('ssh').onclick()
  assert.equal(get('hosts').children[0].textContent,'lab')
  get('host').value = ' lab '
  get('directory').value = '/home/test/.codex'
  await get('connect').onsubmit({preventDefault(){}})
  assert.equal(lastScan.mode,'ssh')
  assert.equal(lastScan.remote.host,'lab')
  assert.equal(lastScan.remote.directory,'/home/test/.codex')
  assert.equal(get('root').textContent,'SSH · lab')
  assert.equal(get('local').hidden,false)
  await get('refresh').onclick()
  assert.equal(lastScan.mode,'refresh')
  assert.equal(get('local').hidden,false)
  await get('local').onclick()
  assert.equal(lastScan.mode,'default')
  assert.equal(get('local').hidden,true)
})
