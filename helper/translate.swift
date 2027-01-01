// Menerjemahkan baris lirik di Mac ini lewat framework Translation, yang hanya ada untuk Swift.
//
//     translate <bahasa tujuan> < baris lirik
//
// Untuk setiap baris masukan mencetak satu baris, begitu selesai diterjemahkan. Baris kosong
// berarti tidak perlu diterjemahkan. Keluar dengan status 2 bila paket bahasanya belum diunduh.

import Foundation
import NaturalLanguage
import Translation

let notInstalled: Int32 = 2

@main
struct Translate {
    static func main() async throws {
        let target = CommandLine.arguments[1]
        var lines: [String] = []
        while let line = readLine() { lines.append(line) }

        // Lagu Asia sering memuat beberapa baris Inggris, jadi keduanya diterjemahkan terpisah.
        let asian = lines.filter(hasAsianScript)
        let main = dominantLanguage(of: asian.isEmpty ? lines : asian)
        var sessions: [String: TranslationSession] = [:]
        for source in Set([main, "en"]) where !isSame(source, target) {
            let pair = (Locale.Language(identifier: source), Locale.Language(identifier: target))
            switch await LanguageAvailability().status(from: pair.0, to: pair.1) {
            case .installed:
                sessions[source] = TranslationSession(installedSource: pair.0, target: pair.1)
            case .supported where source == main:
                exit(notInstalled)
            default:
                break
            }
        }

        for line in lines {
            let source = asian.isEmpty || hasAsianScript(line) ? main : "en"
            var translation = ""
            do {
                translation = try await sessions[source]?.translate(line).targetText ?? ""
            } catch TranslationError.nothingToTranslate {}
            print(translation.replacingOccurrences(of: "\n", with: " "))
            fflush(stdout)
        }
    }
}

/// Lagu Indonesia bisa dikenali sebagai Melayu.
func isSame(_ source: String, _ target: String) -> Bool {
    source == target || (source == "ms" && target == "id")
}

func dominantLanguage(of lines: [String]) -> String {
    let recognizer = NLLanguageRecognizer()
    recognizer.processString(lines.joined(separator: "\n"))
    return recognizer.dominantLanguage?.rawValue ?? "en"
}

/// Han, hiragana, katakana, atau hangul.
func hasAsianScript(_ line: String) -> Bool {
    line.unicodeScalars.contains { scalar in
        switch scalar.value {
        case 0x3041...0x30FF, 0x3400...0x9FFF, 0xAC00...0xD7A3: true
        default: false
        }
    }
}
