import Foundation

/// Best-effort secret scrubbing for logs and diagnostics export, mirroring the
/// Linux client: PEM blocks, URL userinfo, platform tokens, Bearer tokens,
/// `--secret-flag value` and `key=value` / `key: value` pairs.
enum Redact {
    static let placeholder = "<redacted>"

    static func scrubSecrets(_ input: String) -> String {
        var text = scrubPem(input)
        text = scrubURLUserinfo(text)
        text = scrubKnownTokens(text)
        text = scrubBearer(text)
        text = scrubSecretFlags(text)
        text = scrubKeyValues(text)
        return text
    }

    // MARK: PEM

    static func scrubPem(_ input: String) -> String {
        guard input.contains("PRIVATE KEY") else { return input }
        var out: [String] = []
        var inBlock = false
        for line in input.split(separator: "\n", omittingEmptySubsequences: false) {
            let text = String(line)
            if !inBlock && text.contains("-----BEGIN ") && text.contains("PRIVATE KEY") {
                inBlock = true
                out.append("<redacted-pem>")
            } else if inBlock {
                if text.contains("-----END ") { inBlock = false }
            } else {
                out.append(text)
            }
        }
        return out.joined(separator: "\n")
    }

    // MARK: URL userinfo

    static func scrubURLUserinfo(_ input: String) -> String {
        let chars = Array(input)
        let stops = "/?#\"')]\u{7D}>,"
        var out = ""
        var i = 0
        while i < chars.count {
            if chars[i] == ":", i + 2 < chars.count, chars[i + 1] == "/", chars[i + 2] == "/" {
                out.append("://")
                i += 3
                let start = i
                while i < chars.count, !chars[i].isWhitespace, !stops.contains(chars[i]) { i += 1 }
                let authority = String(chars[start..<i])
                if let at = authority.lastIndex(of: "@"),
                   authority[authority.startIndex..<at].contains(":") {
                    out.append("<redacted>@")
                    out.append(authority[authority.index(after: at)...])
                } else {
                    out.append(authority)
                }
                continue
            }
            out.append(chars[i])
            i += 1
        }
        return out
    }

    // MARK: Known token shapes

    private static func isCompactTokenChar(_ ch: Character) -> Bool {
        ch.isASCII && (ch.isLetter || ch.isNumber || ch == "_" || ch == "-")
    }

    private static let tokenPrefixes: [(String, Int)] = [
        ("github_pat_", 22), ("ghp_", 20), ("gho_", 20), ("ghu_", 20), ("ghs_", 20),
        ("ghr_", 20), ("AKIA", 16), ("ASIA", 16), ("AIza", 35), ("xoxb-", 10),
        ("xoxa-", 10), ("xoxp-", 10), ("xoxr-", 10), ("xoxs-", 10), ("glpat-", 20),
        ("sk-", 20), ("rk-", 20)
    ]

    static func scrubKnownTokens(_ input: String) -> String {
        let chars = Array(input)
        var out = ""
        var i = 0
        while i < chars.count {
            let prevIsToken = i > 0 && isCompactTokenChar(chars[i - 1])
            var matchedEnd: Int?
            if !prevIsToken {
                for (prefix, minLen) in tokenPrefixes {
                    let pchars = Array(prefix)
                    if i + pchars.count > chars.count { continue }
                    if Array(chars[i..<(i + pchars.count)]) != pchars { continue }
                    var end = i + pchars.count
                    while end < chars.count, isCompactTokenChar(chars[end]) { end += 1 }
                    if end - (i + pchars.count) >= minLen {
                        matchedEnd = end
                        break
                    }
                }
            }
            if let end = matchedEnd {
                out.append(placeholder)
                i = end
            } else {
                out.append(chars[i])
                i += 1
            }
        }
        return out
    }

    // MARK: Bearer

    private static func isValueStop(_ ch: Character) -> Bool {
        if ch.isWhitespace || ch.isNewline { return true }
        if ch.unicodeScalars.contains(where: { CharacterSet.controlCharacters.contains($0) }) { return true }
        return ",;&)]\u{7D}\"'`<>|，。；）".contains(ch)
    }

    static func scrubBearer(_ input: String) -> String {
        let chars = Array(input)
        var out = ""
        var i = 0
        while i < chars.count {
            let boundary = i == 0 || !(chars[i - 1].isASCII && chars[i - 1].isLetter) && !(chars[i - 1].isASCII && chars[i - 1].isNumber)
            if boundary && i + 6 <= chars.count {
                let word = String(chars[i..<(i + 6)])
                let after = i + 6 < chars.count ? chars[i + 6] : nil
                if word.lowercased() == "bearer", after == nil || after == " " || after == "\t" {
                    out.append(word)
                    var j = i + 6
                    while j < chars.count, chars[j] == " " || chars[j] == "\t" {
                        out.append(chars[j])
                        j += 1
                    }
                    let start = j
                    while j < chars.count, !isValueStop(chars[j]) { j += 1 }
                    if j > start { out.append(placeholder) }
                    i = j
                    continue
                }
            }
            out.append(chars[i])
            i += 1
        }
        return out
    }

    // MARK: Key = value

    private static func isSecretKeyName(_ raw: String) -> Bool {
        var text = raw
        while let first = text.first, first == "\"" || first == "'" { text.removeFirst() }
        while let last = text.last, last == "\"" || last == "'" { text.removeLast() }
        while let first = text.first, first == "-" { text.removeFirst() }
        if text.isEmpty { return false }
        let normalized = text.lowercased().replacingOccurrences(of: "-", with: "_")
        let last = normalized.split(separator: ".", omittingEmptySubsequences: false).last.map(String.init) ?? normalized
        return Settings.isSecretEnvKey(last) || Settings.isSecretEnvKey(normalized)
    }

    private static func isKeyChar(_ ch: Character) -> Bool {
        ch.isASCII && (ch.isLetter || ch.isNumber || ch == "_" || ch == "-" || ch == ".")
    }

    static func scrubKeyValues(_ input: String) -> String {
        let chars = Array(input)
        var out = ""
        var i = 0
        while i < chars.count {
            let boundary = i == 0 || !isKeyChar(chars[i - 1])
            if isKeyChar(chars[i]) && boundary {
                let start = i
                while i < chars.count, isKeyChar(chars[i]) { i += 1 }
                let key = String(chars[start..<i])
                var probe = i
                while probe < chars.count, chars[probe] == " " || chars[probe] == "\t" || chars[probe] == "\"" || chars[probe] == "'" {
                    probe += 1
                }
                let separator: Character? = probe < chars.count ? chars[probe] : nil
                if let sep = separator, (sep == "=" || sep == ":"), isSecretKeyName(key) {
                    var value = probe + 1
                    while value < chars.count, chars[value] == " " || chars[value] == "\t" { value += 1 }
                    if sep == "=", value < chars.count, chars[value] == ">" {
                        value += 1
                        while value < chars.count, chars[value] == " " || chars[value] == "\t" { value += 1 }
                    }
                    out.append(contentsOf: chars[start..<value])
                    if value < chars.count {
                        let quote = chars[value]
                        if quote == "\"" || quote == "'" {
                            var end = value + 1
                            while end < chars.count, chars[end] != quote, chars[end] != "\n" { end += 1 }
                            out.append(quote)
                            out.append(placeholder)
                            if end < chars.count, chars[end] == quote {
                                out.append(quote)
                                end += 1
                            }
                            i = end
                        } else {
                            var end = value
                            while end < chars.count, !isValueStop(chars[end]) { end += 1 }
                            if end > value { out.append(placeholder) }
                            i = end
                        }
                    } else {
                        i = value
                    }
                    continue
                }
                out.append(contentsOf: chars[start..<i])
            } else {
                out.append(chars[i])
                i += 1
            }
        }
        return out
    }

    // MARK: --flag value

    static func scrubSecretFlags(_ input: String) -> String {
        let chars = Array(input)
        var out = ""
        var i = 0
        while i < chars.count {
            if chars[i] == "-", i + 1 < chars.count, chars[i + 1] == "-", i == 0 || chars[i - 1].isWhitespace {
                let start = i
                var end = i + 2
                while end < chars.count, !chars[end].isWhitespace { end += 1 }
                let flag = String(chars[start..<end])
                let flagName = flag.split(separator: "=", maxSplits: 1, omittingEmptySubsequences: false).first.map(String.init) ?? flag
                out.append(flag)
                var next = end
                var spaces = ""
                while next < chars.count, chars[next].isWhitespace {
                    spaces.append(chars[next])
                    next += 1
                }
                if !flag.contains("="), isSecretKeyName(flagName), next < chars.count {
                    var valueEnd = next
                    while valueEnd < chars.count, !isValueStop(chars[valueEnd]) { valueEnd += 1 }
                    out.append(spaces)
                    if valueEnd > next {
                        out.append(placeholder)
                        i = valueEnd
                    } else {
                        i = next
                    }
                    continue
                }
                out.append(spaces)
                i = next
                continue
            }
            out.append(chars[i])
            i += 1
        }
        return out
    }
}
