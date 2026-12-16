// Apple Intelligence for Clické's Rust app: the on-device model (FoundationModels), behind a
// tiny C ABI. Rust builds the form to fill (a JSON description of a `DynamicGenerationSchema`)
// and the words; this file only turns them into FoundationModels calls and gives the answer
// back as JSON. Blocking: called from a worker thread, never the main one.
//
// The schema's JSON: {"root": object, "dependencies": [object or choices]} where an object is
// {"name", "description"?, "properties": [{"name", "description"?, "schema": node}]}, choices are
// {"name", "description"?, "anyOf": [String]}, and a node is {"type": "string"}, {"ref": name}
// or {"array": node, "min"?, "max"?}.

import Foundation
import FoundationModels

/// 0 available, 1 this Mac can't, 2 Apple Intelligence is off, 3 the model isn't ready, 4 other.
@_cdecl("clicke_ai_apple_availability")
public func clickeAIAppleAvailability() -> Int32 {
    switch SystemLanguageModel.default.availability {
    case .available:
        return 0
    case .unavailable(let reason):
        switch reason {
        case .deviceNotEligible: return 1
        case .appleIntelligenceNotEnabled: return 2
        case .modelNotReady: return 3
        @unknown default: return 4
        }
    }
}

private struct SchemaError: Error {}

private func string(_ object: [String: Any], _ key: String) -> String? { object[key] as? String }

private func node(_ object: Any?) throws -> DynamicGenerationSchema {
    guard let object = object as? [String: Any] else { throw SchemaError() }
    if string(object, "type") == "string" {
        return DynamicGenerationSchema(type: String.self)
    }
    if let name = string(object, "ref") {
        return DynamicGenerationSchema(referenceTo: name)
    }
    if let item = object["array"] {
        return DynamicGenerationSchema(arrayOf: try node(item), minimumElements: object["min"] as? Int, maximumElements: object["max"] as? Int)
    }
    throw SchemaError()
}

private func named(_ object: Any?) throws -> DynamicGenerationSchema {
    guard let object = object as? [String: Any], let name = string(object, "name") else { throw SchemaError() }
    let description = string(object, "description")
    if let choices = object["anyOf"] as? [String] {
        return DynamicGenerationSchema(name: name, description: description, anyOf: choices)
    }
    guard let properties = object["properties"] as? [[String: Any]] else { throw SchemaError() }
    return DynamicGenerationSchema(name: name, description: description, properties: try properties.map { property in
        guard let name = string(property, "name") else { throw SchemaError() }
        return DynamicGenerationSchema.Property(name: name, description: string(property, "description"), schema: try node(property["schema"]))
    })
}

private func schema(_ json: UnsafePointer<CChar>) throws -> GenerationSchema {
    let data = Data(String(cString: json).utf8)
    guard let object = try JSONSerialization.jsonObject(with: data) as? [String: Any] else { throw SchemaError() }
    let dependencies: [DynamicGenerationSchema] = try (object["dependencies"] as? [Any] ?? []).map { try named($0) }
    return try GenerationSchema(root: try named(object["root"]), dependencies: dependencies)
}

/// 0 when `schema_json` makes a valid form (nothing is generated).
@_cdecl("clicke_ai_apple_check_schema")
public func clickeAIAppleCheckSchema(_ schemaJSON: UnsafePointer<CChar>) -> Int32 {
    (try? schema(schemaJSON)) == nil ? 2 : 0
}

private final class Answer: @unchecked Sendable {
    var status: Int32 = 2
    var json: String?
}

/// Fills the form: 0 and the JSON in `out` (free it with `clicke_ai_free`), 1 the text is too
/// long for the model, 2 it failed.
@_cdecl("clicke_ai_apple_respond")
public func clickeAIAppleRespond(_ instructions: UnsafePointer<CChar>, _ prompt: UnsafePointer<CChar>, _ schemaJSON: UnsafePointer<CChar>, _ temperature: Double, _ out: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>) -> Int32 {
    out.pointee = nil
    guard let schema = try? schema(schemaJSON) else { return 2 }
    let instructions = String(cString: instructions)
    let prompt = String(cString: prompt)
    let answer = Answer()
    let done = DispatchSemaphore(value: 0)
    Task.detached {
        defer { done.signal() }
        let session = LanguageModelSession(model: .default, instructions: instructions)
        do {
            let content = try await session.respond(to: prompt, schema: schema, options: GenerationOptions(temperature: temperature)).content
            answer.json = content.jsonString
            answer.status = 0
        } catch let error as LanguageModelSession.GenerationError {
            if case .exceededContextWindowSize = error {
                answer.status = 1
            }
        } catch {}
    }
    done.wait()
    if answer.status == 0, let json = answer.json {
        out.pointee = strdup(json)
    }
    return answer.status
}

@_cdecl("clicke_ai_free")
public func clickeAIFree(_ pointer: UnsafeMutablePointer<CChar>?) {
    free(pointer)
}
