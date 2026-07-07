import { AgentClient, PinataStorage } from '@injective/agent-sdk'

const privateKey = process.env.INJ_PRIVATE_KEY
const network = process.env.INJ_NETWORK || 'testnet'
const pinataJwt = process.env.PINATA_JWT
const agentName = process.env.AGENT_NAME || 'Cozmio-Recall'
const agentType = process.env.AGENT_TYPE || 'data'
const agentDescription = process.env.AGENT_DESCRIPTION || 'Memory query agent'
const mcpEndpoint = process.env.MCP_ENDPOINT || ''

if (!privateKey) {
  console.error(JSON.stringify({ error: 'INJ_PRIVATE_KEY not set' }))
  process.exit(1)
}

if (!pinataJwt) {
  console.error(JSON.stringify({ error: 'PINATA_JWT not set' }))
  process.exit(1)
}

try {
  const client = new AgentClient({
    privateKey,
    network,
    storage: new PinataStorage({ jwt: pinataJwt }),
  })

  const services = mcpEndpoint
    ? [{ type: 'mcp', url: mcpEndpoint }]
    : []

  const result = await client.register({
    name: agentName,
    type: agentType,
    builderCode: 'cozmio',
    wallet: client.address,
    description: agentDescription,
    services,
    x402: true,
  })

  console.log(JSON.stringify({
    agentId: result.agentId.toString(),
    identityTuple: result.identityTuple,
    cardUri: result.cardUri,
    scanUrl: result.scanUrl,
    address: client.address,
    injAddress: client.injAddress,
    registeredAt: new Date().toISOString(),
  }))
} catch (err) {
  console.error(JSON.stringify({
    error: err instanceof Error ? err.message : String(err),
  }))
  process.exit(1)
}
