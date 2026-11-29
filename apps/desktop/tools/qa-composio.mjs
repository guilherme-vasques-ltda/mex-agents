import { chromium, expect } from '@playwright/test'
import { createServer } from 'vite'

const server = await createServer({
  configFile: 'vite.demo.config.ts',
  server: { host: '127.0.0.1', hmr: false },
})
let browser
try {
  await server.listen(0)
  const url = new URL('qa-composio.html', server.resolvedUrls.local[0])
  browser = await chromium.launch({ executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE })
  for (const search of ['', '?conversa', '?conversa&pendente', '?desligado', '?em-breve', '?catalogo', '?catalogo&desligado', '?catalogo&nuvem-indisponivel', '?catalogo&vencida']) {
    const page = await browser.newPage()
    const falhas = []
    page.on('pageerror', (error) => falhas.push(error))
    await page.route('**/*', (route) => {
      if (new URL(route.request().url()).origin === url.origin) return route.continue()
      falhas.push(new Error('A demo tentou acessar um endereço externo.'))
      return route.abort()
    })
    url.search = search
    await page.goto(url.href, { waitUntil: 'domcontentloaded', timeout: 60000 })
    if (search.includes('catalogo')) {
      const ficha = (nome) => page.getByRole('button', { name: `Abrir ${nome}`, exact: true })
      for (const nome of ['Google', 'Microsoft', 'Canva']) await expect(ficha(nome)).toBeVisible()
      if (search.includes('desligado') || search.includes('nuvem-indisponivel')) await expect(ficha('Outlook')).toBeVisible()
      else await expect(ficha('Outlook')).toBeHidden()
      const grupoGoogle = page.getByRole('region', { name: 'Google', exact: true })
      if (search === '?catalogo') {
        await expect(grupoGoogle).toHaveCount(0)
        await expect(ficha('Gmail')).toBeHidden()
        const busca = page.getByRole('textbox')
        await busca.fill('Gmail')
        await expect(ficha('Gmail')).toBeVisible()
        await expect(ficha('Microsoft')).toBeHidden()
        await busca.clear()
        await expect(ficha('Gmail')).toBeHidden()
        const avancado = page.locator('summary').filter({ hasText: 'Avançado' })
        await avancado.focus()
        await page.keyboard.press('Enter')
        await expect(ficha('Gmail')).toHaveCount(1)
        await expect(ficha('Gmail')).toBeVisible()
        await expect(ficha('Outlook')).toBeVisible()
        await ficha('Google').click()
        await expect(page.getByRole('button', { name: 'Conectar', exact: true })).toBeVisible()
      } else {
        await expect(grupoGoogle.getByText('Gmail', { exact: true })).toBeVisible()
        await grupoGoogle.getByRole('button', { name: 'Conectar o Google' }).click()
        await expect(page.getByRole('heading', { name: 'Gmail', exact: true })).toBeVisible()
      }
    } else if (search === '?desligado' || search === '?em-breve') {
      const aviso = search === '?desligado'
        ? 'A conexão de nuvem não está disponível nesta sessão.'
        : 'Ainda não disponível'
      await expect(page.getByText(aviso, { exact: true })).toBeVisible()
      await expect(page.getByRole('button', { name: 'Conectar', exact: true })).toHaveCount(0)
    } else {
      await expect(page.getByText('Os dados das ações passam pelo Composio', { exact: false })).toBeVisible()
      await page.getByRole('button', { name: 'Conectar', exact: true }).click()
      await expect(page.getByText('Google 1')).toHaveCount(0)
      await page.getByRole('button', { name: 'Conferir conexão' }).click()
      if (search.includes('pendente')) {
        await expect(page.getByRole('button', { name: 'Conferir conexão' })).toBeEnabled()
        await expect(page.getByText('Google 1')).toHaveCount(0)
      } else {
        await expect(page.getByText('Google 1')).toBeVisible()
        await expect(page.getByText('Conta conectada. As permissões ainda não foram confirmadas.')).toBeVisible()
      }
    }
    if (falhas.length) throw new AggregateError(falhas, 'Falhas na demo local.')
    await page.close()
  }
  console.log('Ficha, conversa, tentativa pendente, serviço desligado, ficha em breve e catálogo passaram.')
} finally {
  await browser?.close()
  await server.close()
}
