// Whether the line the cursor is on asks for a secret: then the screen is kept out of screenshots, recordings and
// the recents (FLAG_SECURE) until it no longer does.

const PEDE = /(password|passphrase|passcode|senha|contrase(ñ|n)a|\bpin\b|verification code|código de verificação|one-time code|token)/i;

/** `linha`: the cursor's line, up to the cursor. */
export function pedeSenha(linha: string): boolean {
  const l = linha.trimEnd();
  return l.length > 0 && l.length <= 300 && /[:：?]$/.test(l) && PEDE.test(l);
}
