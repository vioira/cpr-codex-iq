// 本机集成测试专用的 Responses 上游，不记录凭据或题目原文
import { createHash, randomUUID } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { setTimeout as wait } from 'node:timers/promises'

const models = ['gpt-5.4', 'gpt-5.5', 'gpt-5.4-mini', 'gpt-5.3-codex', 'gpt-6.3-astra']
const samples = JSON.parse(readFileSync(new URL('./dubias-sample.json', import.meta.url), 'utf8'))
let running = 0
const log = []
const config = { third: '', delay: 190, fail: '', noUsage: false, wrong: '', openDelay: 0, hold: [] }

function answer(text, name, image) {
  if (text.includes('苹果味')) {
    return ['candy', name === config.wrong ? '答案：22' : '取 9 颗圆形和 12 颗五角星。圆形中必有苹果或桃子，五角星中两种口味都有。枚举两种形状的最坏分布可知少一颗不能保证。\n答案：21']
  }
  if (text.includes('鹈鹕')) {
    return ['pelican', '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 500 250"><rect width="500" height="250" fill="#faf7ee"/><g stroke="#415c62" stroke-width="5" fill="none"><circle cx="154" cy="174" r="52"/><circle cx="352" cy="174" r="52"/><path stroke="#129a89" d="M154 174l56-81 34 81zM244 174l78-79 30 79M322 95H210m112 0-11-20h28"/></g><path d="M174 40q-23 63 56 60l58-53q-30-56-53-10l-9 10z" fill="white" stroke="#415c62" stroke-width="4"/><path d="M260 35h117q-90 46-117 0M237 99l25 38-23 37h23" fill="#e7a33a" stroke="#e7a33a" stroke-width="6"/><circle fill="#243b39" cx="265" cy="29" r="4"/><g stroke="#76979f" stroke-width="2"><path d="M103 174h102M154 122v104"/><animateTransform attributeName="transform" type="rotate" from="0 154 174" to="360 154 174" dur="2s" repeatCount="indefinite"/></g></svg>']
  }
  if (text.includes('庞贝')) {
    const pairs = image?.startsWith('data:image/png;base64,')
      ? 'AF BC BG BH CF CG CH DE DH DI FG HI CD DF EI'
      : 'AD AF AH AI AB BE BF BI CD CE CG CI DG DH DI EI'
    const edges = pairs.split(' ').map(([a, b]) => ({ a, b }))
    return ['pompeii', JSON.stringify({edges})]
  }
  const index = log.filter(e => e.name === name && e.question === 'fingerprint').length % 3
  if (index === 2 && ['lateInvalid', 'fullInvalid', 'rejected', 'incomplete', 'failedEvent'].includes(config.third)) {
    const count = text.match(/\d+/g).map(Number).find(n => n >= 292 && n <= 332)
    const values = [...JSON.parse(samples[index]), ...JSON.parse(samples[0])]
    return ['fingerprint', values.slice(0, count).join(', '), 3]
  }
  const extra = index === 2 && config.third === 'long' ? ' '.repeat(65536) : ''
  return ['fingerprint', samples[index] + extra, index + 1]
}

const server = createServer(async (req, res) => {
  const url = new URL(req.url, 'http://localhost')
  const json = (obj, status=200) => {
    res.writeHead(status, {'content-type':'application/json'})
    res.end(JSON.stringify(obj))
  }
  let body = ''
  for await (const chunk of req) body += chunk
  const params = body ? JSON.parse(body) : {}
  if (url.pathname === '/log') return json({running, log})
  if (url.pathname === '/config' && req.method === 'POST') {
    for (const key of Object.keys(config)) if (key in params) config[key] = params[key]
    if (params.reset) log.length = 0
    return json(config)
  }
  const name = url.pathname.split('/')[1]
  if (url.pathname.endsWith('/models'))
    return json({object:'list',data:models.map(id => ({id,object:'model',owned_by:'local',created:1700000000}))})
  if (!url.pathname.endsWith('/responses')) return json({error:{message:'Unknown mock endpoint'}},404)
  const image = params.input.flatMap(item => item.content).find(part => part.type === 'input_image')?.image_url
  const [question, text, round] = answer(JSON.stringify(params.input), name, image)
  const entry = {
    name, question, round, model: params.model, effort: params.reasoning?.effort,
    persistentDeadline: params.reasoning?.experimental?.persistent?.deadline,
    toolTypes: params.tools?.map(tool => tool.type),
    imageSha256: image && createHash('sha256').update(image.split(',')[1], 'base64').digest('hex'),
    running: ++running, start: Date.now(),
  }
  log.push(entry)
  res.on('close', () => {
    --running
    entry.end = Date.now()
    entry.aborted = !res.writableEnded
  })
  const current = {...config}
  if (name === current.fail || (round === 3 && current.third === 'fail')) return json({error:{message:'Mock unavailable',type:'invalid_request_error',code:'invalid_request_error'}},400)
  if (current.openDelay) await wait(current.openDelay)
  if (res.destroyed) return
  res.writeHead(200, {'content-type':'text/event-stream','cache-control':'no-cache'})
  let sequence_number = 0
  function send(type, data) {
    res.write('event: '+type+'\ndata: '+ JSON.stringify({type,sequence_number:sequence_number++,...data}) + '\n\n')
  }
  const id = 'resp_'+randomUUID().replaceAll('-','')
  const msg = {type:'message',id:'msg_'+id.slice(5),role:'assistant',status:'in_progress',content:[]}
  const response = {id,object:'response',created_at:Math.floor(Date.now()/1000),model:params.model,status:'in_progress',output:[],error:null}
  send('response.created',{response})
  send('response.in_progress',{response})
  if (entry.persistentDeadline) {
    // 托管时钟在同一个响应中返回结果，随后模型继续作答。
    const now = new Date(entry.start).toISOString()
    const deadline = new Date(entry.start + 24 * 60 * 60 * 1000).toISOString()
    const items = [
      {type:'reasoning_deadline', id:'rd_1', deadline, reason:'activated'},
      {type:'current_time_reminder', id:'ctr_1', current_time:now},
      {type:'clock_call', id:'cc_1', call_id:'call_1'},
      {type:'clock_call_output', id:'cco_1', call_id:'call_1', output:now},
    ]
    for (const item of items) {
      const output_index = response.output.length
      send('response.output_item.added',{output_index,item})
      send('response.output_item.done',{output_index,item})
      response.output.push(item)
    }
  }
  const output_index = response.output.length
  send('response.output_item.added',{output_index,item:msg})
  const ref = {item_id:msg.id,output_index,content_index:0}
  const part = {type:'output_text',text:'',annotations:[]}
  send('response.content_part.added',{...ref,part})
  const size = round === 3 && current.third === 'long' ? 512 : Math.ceil(text.length/4)
  for(let i=0; i<text.length;i+=size){
    await wait(current.delay)
    if (res.destroyed) return
    send('response.output_text.delta',{...ref,delta:text.slice(i,i+size)})
    // 首段正文后可独立挂起指定账号，由测试控制完成顺序。
    while (config.hold.includes(name) && !res.destroyed) await wait(25)
  }
  // 同一个流内校验错误，分别发生在正文仍是片段和已收到完整消息之后。
  function invalidStream(code = 'invalid_request_error') {
    send('error', {error:{message:'Mock stream error',type:'invalid_request_error',code}})
    res.end()
  }
  if (round === 3 && ['partialInvalid', 'fullInvalid'].includes(current.third)) {
    await wait(current.delay)
    return invalidStream()
  }
  part.text = text
  msg.content = [part]
  msg.status = 'completed'
  send('response.output_text.done',{...ref,text})
  send('response.content_part.done',{...ref,part})
  send('response.output_item.done',{output_index,item:msg})
  response.output.push(msg)
  if (round === 3 && ['lateInvalid', 'doneInvalid', 'rejected'].includes(current.third)) {
    await wait(current.delay)
    return invalidStream(current.third === 'rejected' ? 'invalid_prompt' : undefined)
  }
  if (round === 3 && current.third === 'incomplete') {
    response.status = 'incomplete'
    response.incomplete_details = {reason:'max_output_tokens'}
    send('response.incomplete',{response})
    return res.end()
  }
  if (round === 3 && current.third === 'failedEvent') {
    response.status = 'failed'
    response.error = {type:'invalid_request_error',code:'invalid_request_error',message:'Mock failure'}
    send('response.failed',{response})
    return res.end()
  }
  response.status = 'completed'
  if (!current.noUsage) response.usage = {input_tokens:194,output_tokens:486,total_tokens:680,output_tokens_details:{reasoning_tokens:175},input_tokens_details:{cached_tokens:0}}
  send('response.completed',{response})
  res.end()
})
server.listen(28482,'127.0.0.1',()=>console.log('本地测试上游已启动'))
