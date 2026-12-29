import Foundation

/// Atomic 0600 file writes (same-directory temp file + fsync + rename).
enum AtomicFile {
    static func write(_ data: Data, to url: URL, mode: mode_t = 0o600) throws {
        let fm = FileManager.default
        let dir = url.deletingLastPathComponent()
        do {
            try fm.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        } catch {
            throw ServiceError(
                zh: "无法创建目录 \(dir.path)：\(error.localizedDescription)",
                en: "Cannot create directory \(dir.path): \(error.localizedDescription)"
            )
        }
        let tmp = dir.appendingPathComponent(".\(url.lastPathComponent).tmp-\(getpid())-\(UUID().uuidString)")
        let fd = open(tmp.path, O_WRONLY | O_CREAT | O_EXCL, mode)
        guard fd >= 0 else {
            let reason = String(cString: strerror(errno))
            throw ServiceError(zh: "无法创建临时文件 \(tmp.path)：\(reason)", en: "Cannot create temp file \(tmp.path): \(reason)")
        }
        var committed = false
        defer {
            close(fd)
            if !committed { unlink(tmp.path) }
        }
        let wrote: Bool = data.withUnsafeBytes { (buffer: UnsafeRawBufferPointer) -> Bool in
            guard let base = buffer.baseAddress else { return data.isEmpty }
            var offset = 0
            while offset < data.count {
                let n = write(fd, base + offset, data.count - offset)
                if n < 0 {
                    if errno == EINTR { continue }
                    return false
                }
                offset += n
            }
            return true
        }
        guard wrote, fsync(fd) == 0 else {
            let reason = String(cString: strerror(errno))
            throw ServiceError(zh: "写入失败 \(url.path)：\(reason)", en: "Write failed \(url.path): \(reason)")
        }
        guard rename(tmp.path, url.path) == 0 else {
            let reason = String(cString: strerror(errno))
            throw ServiceError(zh: "无法替换文件 \(url.path)：\(reason)", en: "Cannot replace file \(url.path): \(reason)")
        }
        committed = true
    }

    static func writeJSON<T: Encodable>(_ value: T, to url: URL) throws {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
        var data: Data
        do {
            data = try encoder.encode(value)
        } catch {
            throw ServiceError(zh: "JSON 序列化失败：\(error.localizedDescription)", en: "JSON encoding failed: \(error.localizedDescription)")
        }
        data.append(0x0A)
        try write(data, to: url)
    }
}
