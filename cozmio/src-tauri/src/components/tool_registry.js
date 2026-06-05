/**
 * Tool registry — maps tool names to UI renderers.
 *
 * RP-4: The tool UI shows what physical file operation happened.
 * It may show the root alias. It must not display synthetic reasoning
 * such as purpose labels, state labels, or recommended next files.
 */

/** Derive a root alias from a file path. */
function deriveRoot(pathStr) {
  if (!pathStr) return ''
  const p = pathStr.replace(/\\/g, '/')
  if (p.includes('/world/')) return 'world'
  if (p.includes('/memory/')) return 'memory'
  if (p.includes('/workspace/')) return 'workspace'
  if (p.includes('/capabilities/')) return 'capabilities'
  return ''
}

/** Shorten an absolute path to relative form. */
function relativePath(pathStr) {
  if (!pathStr) return '?'
  const p = pathStr.replace(/\\/g, '/')
  const markers = ['/world/', '/memory/', '/workspace/', '/capabilities/']
  for (const m of markers) {
    const idx = p.indexOf(m)
    if (idx >= 0) return p.slice(idx + 1)
  }
  return p.replace(/^.*\//, '')
}

export const TOOL_RENDERERS = {
  read: {
    userFacingName: 'Read',
    renderInput(args) {
      const p = args.path || '?'
      const short = relativePath(p)
      return args.offset ? `${short}:${args.offset}-${(args.offset||0)+(args.limit||2000)}` : short
    },
    renderResultSummary(responseJson) {
      try {
        const r = typeof responseJson === 'string' ? JSON.parse(responseJson) : responseJson
        const output = String(r.output || '')
        const pathMatch = output.match(/path="([^"]+)"/)
        const totalLinesMatch = output.match(/total_lines="(\d+)"/)
        const servedMatch = output.match(/served="([^"]+)"/)

        const root = pathMatch ? deriveRoot(pathMatch[1]) : ''
        const lines = totalLinesMatch ? `${totalLinesMatch[1]} lines` : ''
        const served = servedMatch ? servedMatch[1] : ''

        const parts = []
        if (root) parts.push(root)
        if (lines) parts.push(lines)
        if (served && served !== 'none') parts.push(`served ${served}`)
        return parts.join(' · ') || `${output.length} bytes`
      } catch { return `${String(responseJson).length} bytes` }
    },
  },
  grep: {
    userFacingName: 'Grep',
    renderInput(args) {
      const pattern = args.pattern || '(empty pattern)'
      const path = args.path ? relativePath(args.path) : ''
      return path ? `${pattern} in ${path}` : pattern
    },
    renderResultSummary(responseJson) {
      try {
        const r = typeof responseJson === 'string' ? JSON.parse(responseJson) : responseJson
        const mode = r.mode || 'content'
        if (mode === 'count') return `count: ${r.count || 0}`
        if (mode === 'files_with_matches') {
          const files = (r.output || '').split('\n').filter(Boolean)
          return `${files.length} files`
        }
        const lines = (r.output || '').split('\n').filter(Boolean)
        return `${lines.length} matches`
      } catch { return `${String(responseJson).length} bytes` }
    },
  },
  glob: {
    userFacingName: 'Glob',
    renderInput(args) { return args.pattern || '(empty pattern)' },
    renderResultSummary(responseJson) {
      try {
        const r = typeof responseJson === 'string' ? JSON.parse(responseJson) : responseJson
        const files = Array.isArray(r.files) ? r.files : []
        return `${files.length} files`
      } catch { return `${String(responseJson).length} bytes` }
    },
  },
  write: {
    userFacingName: 'Write',
    renderInput(args) {
      const p = args.path || '?'
      const mode = args.mode || 'replace'
      return `${relativePath(p)} (${mode})`
    },
    renderResultSummary(responseJson) {
      try {
        const r = typeof responseJson === 'string' ? JSON.parse(responseJson) : responseJson
        return String(r.output || '').slice(0, 60) || 'written'
      } catch { return 'written' }
    },
  },
}

export function getToolRenderer(name) {
  return TOOL_RENDERERS[name] || {
    userFacingName: name,
    renderInput(args) { return JSON.stringify(args).slice(0, 80) },
    renderResultSummary(responseJson) { return `${String(responseJson).length} bytes` },
  }
}
