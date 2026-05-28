export const TOOL_RENDERERS = {
  read: {
    userFacingName: 'Read',
    renderInput(args) {
      const p = args.path || '?'
      const short = p.replace(/^.*[\\/]/, '')
      return args.offset ? `${short}:${args.offset}-${(args.offset||0)+(args.limit||2000)}` : short
    },
    renderResultSummary(responseJson) {
      try {
        const r = typeof responseJson === 'string' ? JSON.parse(responseJson) : responseJson
        const lines = (r.content || '').split('\n').length
        return `${lines} lines`
      } catch { return `${String(responseJson).length} bytes` }
    },
  },
  grep: {
    userFacingName: 'Grep',
    renderInput(args) { return args.pattern || '(empty pattern)' },
    renderResultSummary(responseJson) {
      try {
        const r = typeof responseJson === 'string' ? JSON.parse(responseJson) : responseJson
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
}

export function getToolRenderer(name) {
  return TOOL_RENDERERS[name] || {
    userFacingName: name,
    renderInput(args) { return JSON.stringify(args).slice(0, 80) },
    renderResultSummary(responseJson) { return `${String(responseJson).length} bytes` },
  }
}
