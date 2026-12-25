import { beforeEach, describe, expect, it, vi } from 'vitest'

const gmMock = vi.hoisted(() => ({
  xmlhttpRequest: vi.fn(),
}))

vi.mock('$', () => ({
  GM_xmlhttpRequest: gmMock.xmlhttpRequest,
}))

import { createGmServiceTransport } from '../../../src/platform/http/gm-service-transport'

beforeEach(() => {
  gmMock.xmlhttpRequest.mockReset()
})

describe('createGmServiceTransport', () => {
  it('attaches X-Any-Music-Client: userscript and supports both local and cloud URLs', async () => {
    gmMock.xmlhttpRequest.mockImplementation((details) => {
      details.onload({
        status: 200,
        statusText: 'OK',
        responseHeaders: 'Content-Type: application/json\r\nETag: "lib-1"\r\n',
        responseText: '{"status":"ok","mode":"local-service","schemaVersion":4}',
      })
      return { abort: vi.fn() }
    })

    const transport = createGmServiceTransport()
    const response = await transport.send({
      url: 'http://127.0.0.1:8787/api/v1/health',
      method: 'GET',
      headers: { Authorization: 'Bearer token-1' },
      responseType: 'text',
      timeoutMs: 5_000,
    })

    expect(response.status).toBe(200)
    expect(response.headers['content-type']).toBe('application/json')
    expect(response.headers.etag).toBe('"lib-1"')
    expect(gmMock.xmlhttpRequest).toHaveBeenCalledWith(
      expect.objectContaining({
        url: 'http://127.0.0.1:8787/api/v1/health',
        anonymous: true,
        headers: expect.objectContaining({
          'X-Any-Music-Client': 'userscript',
          Authorization: 'Bearer token-1',
        }),
      }),
    )
  })
})
