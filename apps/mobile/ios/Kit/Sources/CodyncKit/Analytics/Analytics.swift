// Modified from Codync v2.20.3 (Apache-2.0, github.com/leepokai/Codync); see MODIFICACOES.md.
import CryptoKit
import Foundation
import PostHog

/// Typed catalog shared by the app's meaningful action call sites.
/// Only the app calls it; widgets and the notification extension never do.
@MainActor
public final class Analytics {
    public static let shared = Analytics()

    /// One event in PostHog's `/batch/` body.
    struct Event: Encodable, Equatable {
        let uuid = UUID()
        let event: String
        let distinct_id: String
        let timestamp: String
        let properties: [String: Value]
    }

    enum Value: Encodable, Equatable, Sendable {
        case string(String), bool(Bool), int(Int), array([Value]), object([String: Value])

        func encode(to encoder: Encoder) throws {
            var c = encoder.singleValueContainer()
            switch self {
            case .string(let s): try c.encode(s)
            case .bool(let b): try c.encode(b)
            case .int(let i): try c.encode(i)
            case .array(let a): try c.encode(a)
            case .object(let o): try c.encode(o)
            }
        }
    }

    private struct Batch: Encodable {
        let api_key: String
        let batch: [Event]
    }

    static let apiKey = ""
    /// Preferências herdadas não reativam telemetria.
    public static let enabledKey = "analyticsEnabled"
    private static let installKey = "analyticsInstallID"
    private static let identifiedKey = "analyticsIdentifiedUsers"
    private static let sessionKey = "analyticsSession"
    private static let batchSize = 20
    private static let maxPending = 500
    private static let flushDelay = Duration.seconds(30)

    /// The signed-in Codync account, read at capture time; nil = anonymous install ID.
    public var userID: @MainActor () -> String? = { nil }
    /// The app sets this after it has initialized PostHog; without configuration captures remain no-ops.
    public var postHogIsConfigured: @MainActor () -> Bool = { false }
    /// What `app_opened` says about this iPhone, read on each trip to the foreground; nil = unknown.
    public var foregroundState: @MainActor () async -> (notifications: AnalyticsEvent.Notifications?, widgets: Int?) = { (nil, nil) }
    private let defaults: UserDefaults
    private let upload: @Sendable (Data) async -> Bool
    private(set) var pending: [Event] = []
    private var timer: Task<Void, Never>?
    /// The batch on its way.
    private var sending: Task<Void, Never>?
    private var foreground = false
    private var session = AnalyticsSession()
    /// The session the last launch ended in: where a crash MetricKit reports now happened.
    private let lastLaunchSession: String?

    init(defaults: UserDefaults = .standard, upload: @escaping @Sendable (Data) async -> Bool = Analytics.post) {
        self.defaults = defaults
        self.upload = upload
        lastLaunchSession = defaults.string(forKey: Self.sessionKey)
    }

    public var isEnabled: Bool { false }

    /// Turning it off drops everything not yet sent.
    public func setEnabled(_ enabled: Bool) {
        defaults.set(false, forKey: Self.enabledKey)
        pending = []
        timer?.cancel()
        timer = nil
    }

    public func capture(_ event: AnalyticsEvent) {
        guard postHogIsConfigured() else { return }
        PostHogSDK.shared.capture(event.name, properties: event.properties.mapValues(Self.postHogValue))
    }

    private static func postHogValue(_ value: Value) -> Any {
        switch value {
        case .string(let string): string
        case .bool(let bool): bool
        case .int(let int): int
        case .array(let values): values.map(postHogValue)
        case .object(let values): values.mapValues(postHogValue)
        }
    }

    func record(_ name: String, _ extra: [String: Value]) {
        guard isEnabled else { return }
        record(name, extra, sessionID: currentSession())
    }

    /// A crash MetricKit reported from the last launch, in the session that launch ended in.
    func recordCrash(_ properties: [String: Value]) {
        guard isEnabled else { return }
        record("$exception", properties, sessionID: lastLaunchSession)
    }

    /// One event for the signed-in account (merging the install ID into it once), else the install ID.
    private func record(_ name: String, _ extra: [String: Value], sessionID: String?) {
        if let user = userID() {
            var identified = defaults.stringArray(forKey: Self.identifiedKey) ?? []
            if !identified.contains(user) {
                enqueue("$identify", user, ["$anon_distinct_id": .string(installID)], sessionID)
                identified.append(user)
                defaults.set(identified, forKey: Self.identifiedKey)
            }
            enqueue(name, user, extra, sessionID)
        } else {
            enqueue(name, installID, extra, sessionID)
        }
    }

    /// A computer's analytics key, the same hash its host sends: joins `computer_paired` with that
    /// computer's events without revealing the id the relay knows it by.
    nonisolated public static func computerTag(_ id: ComputerID) -> String {
        SHA256.hash(data: Data("codync-analytics:\(id)".utf8)).prefix(8).map { String(format: "%02x", $0) }.joined()
    }

    /// Keeps the legacy foreground bookkeeping; PostHog's lifecycle autocapture records app opens.
    public func becameActive() {
        foreground = true
    }

    /// Sends everything queued and returns once it's sent or failed; the app holds background time for it.
    public func enteredBackground() async {
        foreground = false
        await sending?.value
        await flush()?.value
    }

    /// The upload it started; nil when nothing needs to (or can) go now.
    @discardableResult
    func flush() -> Task<Void, Never>? {
        timer?.cancel()
        timer = nil
        guard sending == nil, !pending.isEmpty, isEnabled,
              let body = try? JSONEncoder().encode(Batch(api_key: Self.apiKey, batch: pending)) else { return nil }
        let sent = Set(pending.map(\.uuid))
        let task = Task {
            let ok = await upload(body)
            sending = nil
            if ok { pending.removeAll { sent.contains($0.uuid) } }
            if !pending.isEmpty { scheduleFlush() }
        }
        sending = task
        return task
    }

    private var installID: String {
        if let id = defaults.string(forKey: Self.installKey) { return id }
        let id = UUID().uuidString
        defaults.set(id, forKey: Self.installKey)
        return id
    }

    /// Kept for the next launch, whose crash reports belong to it.
    private func currentSession() -> String {
        let id = session.id(at: .now)
        defaults.set(id, forKey: Self.sessionKey)
        return id
    }

    private func enqueue(_ name: String, _ distinctID: String, _ extra: [String: Value], _ sessionID: String?) {
        var properties = Self.common.merging(extra) { $1 }
        properties["$process_person_profile"] = .bool(true)
        properties["$session_id"] = sessionID.map(Value.string)
        pending.append(Event(event: name, distinct_id: distinctID,
                             timestamp: Date.now.ISO8601Format(), properties: properties))
        if pending.count > Self.maxPending { pending.removeFirst(pending.count - Self.maxPending) }
        if pending.count >= Self.batchSize { flush() } else { scheduleFlush() }
    }

    private func scheduleFlush() {
        guard timer == nil else { return }
        timer = Task { [weak self] in
            try? await Task.sleep(for: Self.flushDelay)
            guard !Task.isCancelled else { return }
            self?.timer = nil
            self?.flush()
        }
    }

    static let common: [String: Value] = {
        let os = ProcessInfo.processInfo.operatingSystemVersion
        // The Codync Dev app is a release build too: its environment, not DEBUG, says which.
        #if DEBUG
        let env = "dev"
        #else
        let env = AppEnvironment.current == .main ? "main" : "dev"
        #endif
        return [
            "$lib": .string("codync-ios"),
            "app_version": .string(Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? ""),
            "env": .string(env),
            "$os": .string("iOS"),
            "$os_version": .string("\(os.majorVersion).\(os.minorVersion).\(os.patchVersion)"),
        ]
    }()

    /// Sem caminho de rede em nenhum build.
    nonisolated static func post(_ body: Data) async -> Bool { true }
}
