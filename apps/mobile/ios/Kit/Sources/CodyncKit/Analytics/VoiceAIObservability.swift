import Foundation
import PostHog

/// Manual AI Observability for the voice providers that the iOS app contacts directly.
/// A voice call is an AI session; each provider turn gets its own trace.
@MainActor
public final class VoiceAIObservability {
    private struct Generation {
        let provider: String
        let model: String
        let operation: String
        let input: [[String: Any]]
        let tools: [String]
        let stream: Bool
        let spanID: String
        let startedAt: Date
    }

    private let sessionID: String
    private var generations: [String: Generation] = [:]

    public init(callID: UUID) {
        sessionID = callID.uuidString
    }

    /// Starts one provider turn. Audio remains with the provider; only available text is captured.
    public func beginGeneration(provider: VoiceProvider, model: String, operation: String,
                                input: [[String: Any]] = [], tools: [String] = [], stream: Bool = false,
                                traceID: String? = nil) -> String {
        let resolvedTraceID = traceID ?? UUID().uuidString
        generations[resolvedTraceID] = Generation(provider: provider.rawValue, model: model, operation: operation,
                                                   input: input, tools: tools, stream: stream,
                                                   spanID: UUID().uuidString, startedAt: .now)
        return resolvedTraceID
    }

    /// Completes a provider turn without waiting for analytics delivery.
    public func completeGeneration(_ traceID: String, output: String? = nil, error: String? = nil) {
        guard let generation = generations.removeValue(forKey: traceID), Analytics.shared.postHogIsConfigured() else { return }
        var properties: [String: Any] = [
            "$ai_trace_id": traceID,
            "$ai_session_id": sessionID,
            "$ai_span_id": generation.spanID,
            "$ai_span_name": generation.operation,
            "$ai_model": generation.model,
            "$ai_provider": generation.provider,
            "$ai_latency": Date.now.timeIntervalSince(generation.startedAt),
            "$ai_stream": generation.stream,
        ]
        if !generation.input.isEmpty { properties["$ai_input"] = generation.input }
        if !generation.tools.isEmpty {
            properties["$ai_tools"] = generation.tools.map { ["type": "function", "function": ["name": $0]] }
        }
        if let output, !output.isEmpty { properties["$ai_output_choices"] = [["role": "assistant", "content": output]] }
        if let error {
            properties["$ai_is_error"] = true
            properties["$ai_error"] = error
        }
        PostHogSDK.shared.capture("$ai_generation", properties: properties)
    }

    /// Adds an application tool execution to the active provider turn.
    public func captureTool(_ name: String, traceID: String) {
        guard let generation = generations[traceID], Analytics.shared.postHogIsConfigured() else { return }
        PostHogSDK.shared.capture("$ai_span", properties: [
            "$ai_trace_id": traceID,
            "$ai_session_id": sessionID,
            "$ai_span_id": UUID().uuidString,
            "$ai_parent_id": generation.spanID,
            "$ai_span_name": name,
        ])
    }
}
