import type { Traducao } from '../../index.ts'
import type { textos as fonte } from '../../pt-BR/conversa/pdfSenha.ts'

export const textos: Traducao<typeof fonte> = {
  'conversa.pdfSenha.titulo': 'PDF protégé par mot de passe',
  'conversa.pdfSenha.texto': 'Ce PDF est protégé par un mot de passe. Saisissez-le pour que le bot lise le texte.',
  'conversa.pdfSenha.aviso': "Avec le mot de passe, le texte extrait est conservé sans la protection du PDF, à côté de la pièce jointe, et part vers le moteur et le modèle quand la pièce jointe est utilisée. Le mot de passe n'est pas conservé.",
  'conversa.pdfSenha.campo': 'Mot de passe du PDF',
  'conversa.pdfSenha.abrir': 'Ouvrir',
  'conversa.pdfSenha.semSenha': 'Envoyer sans le mot de passe',
  'conversa.pdfSenha.errada': 'Mot de passe incorrect. Réessayez.',
  'conversa.pdfSenha.limite': 'Trop de tentatives. Attendez quelques minutes et réessayez.',
  'conversa.pdfSenha.falhou': "Impossible de confirmer le mot de passe avec le Hub. Le message n'a pas été envoyé.",
}
