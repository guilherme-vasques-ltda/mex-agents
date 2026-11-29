export function isMicrosoftLoginPageURL(url: unknown): url is string {
  return url === 'https://microsoft.com/devicelogin' || url === 'https://www.microsoft.com/link'
}
