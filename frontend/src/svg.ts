// 模型输出只能作为隔离的图片读取，禁止把其节点或脚本插入插件页面
export function svgSource(text: string) {
  const start = text.search(/<svg(?:\s|>)/i)
  const end = text.toLowerCase().lastIndexOf('</svg>')
  if (start < 0 || end <= start)
    return ''
  const source = text.slice(start, end + 6)
  if (/<(?:script|foreignObject|iframe|embed|object|image|audio|video|canvas)\b|\son[a-z]+\s*=|<!DOCTYPE|<!ENTITY|<\?|@import|(?:javascript|data|vbscript):/i.test(source))
    return ''
  if (/\b(?:href|src)\s*=\s*['"]\s*(?!#)|url\(\s*(?:['"]\s*)?(?:https?:|\/\/)/i.test(source))
    return ''
  return source
}

export function previewUrl(text: string, still: boolean) {
  const source = svgSource(text)
  if (!source)
    return ''
  const doc = new DOMParser().parseFromString(source, 'image/svg+xml')
  if (doc.documentElement.localName !== 'svg' || doc.querySelector('parsererror'))
    return ''
  const svg = doc.documentElement
  if (svg.namespaceURI && svg.namespaceURI !== 'http://www.w3.org/2000/svg')
    return ''
  if (!svg.namespaceURI)
    svg.setAttribute('xmlns', 'http://www.w3.org/2000/svg')
  if (doc.querySelectorAll('*').length > 3500)
    return ''
  if (still) {
    for (const element of doc.querySelectorAll('animate,animateTransform,animateMotion,set'))
      element.remove()
    const style = doc.createElementNS('http://www.w3.org/2000/svg', 'style')
    style.textContent = '* { animation: none !important; }'
    svg.append(style)
  }
  const xml = new XMLSerializer().serializeToString(svg)
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(xml)}`
}
