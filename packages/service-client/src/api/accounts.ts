import type { ServiceApiClient } from './client'

export type BackendAccountPlatformId = 'bilibili' | 'netease'

export interface BackendAccountState {
  login: 'unknown' | 'signed-in' | 'signed-out'
  verification: 'unknown' | 'required' | 'not-required'
  connection: 'unknown' | 'available' | 'unavailable'
}

export interface BackendSourceAccount {
  id: string
  platformId: BackendAccountPlatformId
  name: string
  platformUserId?: string
  platformNickname?: string
  status: string
  state: BackendAccountState
  enabled: boolean
  authentication: 'credential' | 'anonymous'
  userAgent: string
  pending: boolean
  createdAtMs: number
  updatedAtMs: number
}

export interface QrStartResponse {
  status: 'waiting'
  qrContent: string
}

export interface QrPollResponse {
  status: 'waiting' | 'scanned' | 'expired' | 'signed-in'
  account?: BackendSourceAccount
}

export interface AccountHttpRequestPayload {
  url: string
  method?: string
  headers?: Record<string, string>
  body?: string
  responseType?: 'text' | 'bytes'
  timeoutMs?: number
  maxResponseBytes?: number
}

export interface AccountHttpWireResponse {
  status: number
  statusText: string
  headers: string
  body: string
  isBinary: boolean
}

export interface MediaGrantResponse {
  grantId: string
  url: string
}

export async function listBackendAccounts(
  client: ServiceApiClient,
  signal?: AbortSignal,
): Promise<BackendSourceAccount[]> {
  const { data } = await client.request<{ accounts: BackendSourceAccount[] }>('api/v1/accounts', {
    method: 'GET',
    signal,
  })
  return data.accounts
}

export async function createBackendAccount(
  client: ServiceApiClient,
  input: { platformId: BackendAccountPlatformId; name: string; pending?: boolean },
  signal?: AbortSignal,
): Promise<BackendSourceAccount> {
  const { data } = await client.request<{ account: BackendSourceAccount }>('api/v1/accounts', {
    method: 'POST',
    body: input,
    signal,
  })
  return data.account
}

export async function updateBackendAccount(
  client: ServiceApiClient,
  accountId: string,
  input: { name?: string; enabled?: boolean },
  signal?: AbortSignal,
): Promise<BackendSourceAccount> {
  const { data } = await client.request<{ account: BackendSourceAccount }>(
    `api/v1/accounts/${encodeURIComponent(accountId)}`,
    { method: 'PATCH', body: input, signal },
  )
  return data.account
}

export async function deleteBackendAccount(
  client: ServiceApiClient,
  accountId: string,
  signal?: AbortSignal,
): Promise<void> {
  await client.request<void>(`api/v1/accounts/${encodeURIComponent(accountId)}`, {
    method: 'DELETE',
    signal,
  })
}

export async function checkBackendAccount(
  client: ServiceApiClient,
  accountId: string,
  signal?: AbortSignal,
): Promise<BackendSourceAccount> {
  const { data } = await client.request<{ account: BackendSourceAccount }>(
    `api/v1/accounts/${encodeURIComponent(accountId)}/check`,
    { method: 'POST', signal },
  )
  return data.account
}

export async function startBackendQrLogin(
  client: ServiceApiClient,
  accountId: string,
  loginId: string,
  signal?: AbortSignal,
): Promise<QrStartResponse> {
  const { data } = await client.request<QrStartResponse>(
    `api/v1/accounts/${encodeURIComponent(accountId)}/qr/start`,
    { method: 'POST', body: { loginId }, signal, timeoutMs: 25_000 },
  )
  return data
}

export async function pollBackendQrLogin(
  client: ServiceApiClient,
  accountId: string,
  loginId: string,
  signal?: AbortSignal,
): Promise<QrPollResponse> {
  const { data } = await client.request<QrPollResponse>(
    `api/v1/accounts/${encodeURIComponent(accountId)}/qr/poll`,
    { method: 'POST', body: { loginId }, signal, timeoutMs: 20_000 },
  )
  return data
}

export async function cancelBackendQrLogin(
  client: ServiceApiClient,
  accountId: string,
  loginId: string,
): Promise<void> {
  await client.request<void>(`api/v1/accounts/${encodeURIComponent(accountId)}/qr/cancel`, {
    method: 'POST',
    body: { loginId },
  })
}

export async function proxyBackendAccountHttp(
  client: ServiceApiClient,
  accountId: string,
  payload: AccountHttpRequestPayload,
  signal?: AbortSignal,
): Promise<AccountHttpWireResponse> {
  const { data } = await client.request<AccountHttpWireResponse>(
    `api/v1/accounts/${encodeURIComponent(accountId)}/http`,
    {
      method: 'POST',
      body: payload,
      signal,
      timeoutMs: (payload.timeoutMs ?? 15_000) + 5_000,
    },
  )
  return data
}

export async function createBackendMediaGrant(
  client: ServiceApiClient,
  input: { accountId: string; url: string; headers?: Record<string, string> },
  signal?: AbortSignal,
): Promise<MediaGrantResponse> {
  const { data } = await client.request<MediaGrantResponse>('api/v1/media/grants', {
    method: 'POST',
    body: {
      accountId: input.accountId,
      url: input.url,
      headers: input.headers ?? {},
    },
    signal,
  })
  return {
    grantId: data.grantId,
    url: client.resolveUrl(data.url),
  }
}

export async function deleteBackendMediaGrant(
  client: ServiceApiClient,
  grantId: string,
): Promise<void> {
  await client.request<void>(`api/v1/media/grants/${encodeURIComponent(grantId)}`, {
    method: 'DELETE',
  })
}
