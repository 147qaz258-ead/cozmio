export const ERROR_RENDERERS = {
  http_status:          { chrome: '⚠ Upstream error' },
  http_transport:       { chrome: '⚠ Network error' },
  stream_heartbeat:     { chrome: '⚠ Model unresponsive' },
  stream_read_failed:   { chrome: '⚠ Stream read failed' },
  parse_failed:         { chrome: '⚠ Parse failed' },
  tool_not_in_whitelist:{ chrome: '⚠ Tool not allowed' },
  tool_http:            { chrome: '⚠ Tool error' },
  max_steps_exceeded:   { chrome: '⚠ Step budget reached' },
  empty_completion:     { chrome: '(no response)' },
  aborted_by_user:      { chrome: '已停止' },
  unknown:              { chrome: '⚠ Error' },
}

export function getErrorRenderer(kind) {
  return ERROR_RENDERERS[kind] || ERROR_RENDERERS.unknown
}
