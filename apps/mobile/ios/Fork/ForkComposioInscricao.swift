import CryptoKit
import Foundation
import LocalAuthentication
import Security

@MainActor
enum ForkComposioInscricao {
    private static let limite: Int64 = 9_007_199_254_740_991
    private static let worker = "mexerica-composio-enroll-worker-v2"
    private static let aparelho = "mexerica-composio-enroll-device-v2"
    private nonisolated static let registro = "mexerica-composio-pairing-record-v2"

    enum Recusa: Error { case semProva, semChave, cancelado }

    struct Vinculo: Equatable {
        let ambiente: String
        let titular: String
        let chavePareada: Data
        let chaveConfirmacao: Data
        let digestTitular: Data
        let geracaoRegistro: Int64
        let epocaPareamento: Int64
        let hub: Data
    }

    struct Desafio {
        let vinculo: Vinculo
        let geracaoRevogada: Int64?
        let nonce: Data
        let emitido: Int64
        let vence: Int64
        let venceRegistro: Int64
        let assinatura: Data
        let assinaturaRegistro: Data

        fileprivate func bytes(dominio: String) -> Data {
            let v = vinculo
            return Data([
                dominio, v.ambiente, v.titular, b64(v.hub), b64(v.chaveConfirmacao),
                String(v.geracaoRegistro), String(v.epocaPareamento), geracaoRevogada == nil ? "create" : "replace",
                String(geracaoRevogada ?? 0), b64(nonce), String(emitido), String(vence),
            ].joined(separator: "\0").utf8)
        }

        fileprivate var bytesRegistro: Data {
            let v = vinculo
            return Data([
                registro, v.ambiente, v.titular, b64(v.chavePareada), b64(v.chaveConfirmacao),
                b64(v.digestTitular),
                String(v.geracaoRegistro), String(v.epocaPareamento), String(venceRegistro),
            ].joined(separator: "\0").utf8)
        }

        private func b64(_ data: Data) -> String {
            data.base64EncodedString().replacingOccurrences(of: "+", with: "-")
                .replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
        }
    }

    struct Raizes {
        let worker: Data
        let admin: Data
    }

    static func confirmar(
        _ desafio: Desafio,
        raizes: Raizes?,
        vinculoAtual: () -> Vinculo?
    ) async throws -> Data {
        let inicio = ContinuousClock.now
        let observado = Int64(Date.now.timeIntervalSince1970 * 1000)
        func agora() -> Int64 {
            let decorrido = inicio.duration(to: .now).components
            let minimo = observado + decorrido.seconds * 1_000 + decorrido.attoseconds / 1_000_000_000_000_000
            return max(minimo, Int64(Date.now.timeIntervalSince1970 * 1000))
        }
        func conferir(_ agora: Int64) throws {
            guard let raizes, let v = vinculoAtual(), v == desafio.vinculo,
                  [v.ambiente, v.titular].allSatisfy({ texto in
                      (1...128).contains(texto.utf8.count) && texto.utf8.allSatisfy {
                          (48...57).contains($0) || (65...90).contains($0) || (97...122).contains($0)
                              || $0 == 45 || $0 == 95
                      }
                  }),
                  (1...limite).contains(v.geracaoRegistro), (1...limite).contains(v.epocaPareamento),
                  desafio.geracaoRevogada.map({ (1...limite).contains($0) }) ?? true,
                  Set([raizes.worker, raizes.admin, v.chavePareada, v.chaveConfirmacao, v.hub]).count == 5,
                  [raizes.worker, raizes.admin, v.chavePareada, v.chaveConfirmacao, v.hub, desafio.nonce]
                      .allSatisfy({ $0.count == 32 }),
                  v.digestTitular.count == 32,
                  desafio.emitido > 0, desafio.emitido <= agora, agora < desafio.vence,
                  desafio.vence <= desafio.venceRegistro, desafio.venceRegistro <= limite,
                  desafio.vence - desafio.emitido <= 120_000,
                  try Curve25519.Signing.PublicKey(rawRepresentation: raizes.worker)
                      .isValidSignature(desafio.assinatura, for: desafio.bytes(dominio: worker)),
                  try Curve25519.Signing.PublicKey(rawRepresentation: raizes.admin)
                      .isValidSignature(desafio.assinaturaRegistro, for: desafio.bytesRegistro)
            else { throw Recusa.semProva }
        }
        try conferir(agora())
        let contexto = LAContext()
        defer { contexto.invalidate() }
        let fingerprint = SHA256.hash(data: desafio.vinculo.hub).prefix(8).map { String(format: "%02X", Int($0)) }.joined()
        let motivo = desafio.geracaoRevogada == nil
            ? String(localized: "Confirmar a inscrição do Hub \(fingerprint) para conexões gerenciadas")
            : String(localized: "Confirmar a troca para o Hub \(fingerprint) nas conexões gerenciadas")
        guard try await contexto.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: motivo)
        else { throw Recusa.cancelado }
        try conferir(agora())
        let chave = try carregar(desafio.vinculo, contexto: contexto)
        try conferir(agora())
        return try chave.signature(for: desafio.bytes(dominio: aparelho))
    }

    static func criarChaveParaRegistro(ambiente: String, titular: String) throws -> Data {
        guard let controle = SecAccessControlCreateWithFlags(
            nil, kSecAttrAccessibleWhenPasscodeSetThisDeviceOnly, .userPresence, nil
        ) else { throw Recusa.semChave }
        let chave = Curve25519.Signing.PrivateKey()
        var q = consulta(ambiente: ambiente, titular: titular)
        q[kSecAttrAccessControl] = controle
        q[kSecValueData] = chave.rawRepresentation
        guard SecItemAdd(q as CFDictionary, nil) == errSecSuccess else { throw Recusa.semChave }
        return chave.publicKey.rawRepresentation
    }

    private static func consulta(ambiente: String, titular: String) -> [CFString: Any] {
        [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: "app.mexerica.ios.composio-enrollment",
            kSecAttrAccount: "\(ambiente):\(titular)",
            kSecAttrSynchronizable: false,
        ]
    }

    private static func carregar(_ vinculo: Vinculo, contexto: LAContext) throws -> Curve25519.Signing.PrivateKey {
        var q = consulta(ambiente: vinculo.ambiente, titular: vinculo.titular)
        q[kSecUseAuthenticationContext] = contexto
        q[kSecReturnData] = true
        q[kSecMatchLimit] = kSecMatchLimitOne
        var item: CFTypeRef?
        guard SecItemCopyMatching(q as CFDictionary, &item) == errSecSuccess,
              let dados = item as? Data, dados.count == 32,
              let chave = try? Curve25519.Signing.PrivateKey(rawRepresentation: dados),
              chave.publicKey.rawRepresentation == vinculo.chaveConfirmacao
        else { throw Recusa.semChave }
        return chave
    }
}
