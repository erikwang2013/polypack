import Foundation
import Darwin
import CSpawn

/// Spawns the sidecar with an explicit argv/env (never a shell), owns its
/// stdout/stderr pipes and process group, and reports a single final outcome.
///
/// All mutable state is touched on `ioQueue` only; `cancel()` may be called
/// from any thread and only flips the cancel flag under a lock.
final class SidecarProcess {
    struct RawOutcome {
        let exitCode: Int32
        let signal: Int32?
        let stderrTail: String
        let cancelled: Bool
        let truncated: Bool
    }

    enum StartError: Error {
        case spawnFailed(Int32)
    }

    private let ioQueue = DispatchQueue(label: "com.polypack.sidecar.io")
    let pid: pid_t
    private let outFD: Int32
    private let errFD: Int32
    private let stdoutLimit: Int
    private let stderrTailLimit: Int
    private let onLine: (String) -> Void
    private let onFinish: (RawOutcome) -> Void

    private var outSource: DispatchSourceRead?
    private var errSource: DispatchSourceRead?
    private var waitStatus: Int32?
    private var outClosed = false
    private var errClosed = false
    private var finished = false
    private var lineBuffer = Data()
    private var stderrTail = Data()
    private var stdoutBytes = 0
    private var truncated = false

    private let cancelLock = NSLock()
    private var cancelRequested = false

    /// Spawn `argv[0]`, returning a started process. Throws `StartError`.
    static func spawn(
        argv: [String],
        env: [String],
        cwd: String,
        stdoutLimit: Int,
        stderrTailLimit: Int,
        onLine: @escaping (String) -> Void,
        onFinish: @escaping (RawOutcome) -> Void
    ) throws -> SidecarProcess {
        var argvPtrs: [UnsafePointer<CChar>?] = []
        var envPtrs: [UnsafePointer<CChar>?] = []
        defer {
            for ptr in argvPtrs {
                if let value = ptr { free(UnsafeMutablePointer(mutating: value)) }
            }
            for ptr in envPtrs {
                if let value = ptr { free(UnsafeMutablePointer(mutating: value)) }
            }
        }
        for arg in argv {
            guard let dup = strdup(arg) else { throw StartError.spawnFailed(ENOMEM) }
            argvPtrs.append(UnsafePointer(dup))
        }
        for entry in env {
            guard let dup = strdup(entry) else { throw StartError.spawnFailed(ENOMEM) }
            envPtrs.append(UnsafePointer(dup))
        }
        argvPtrs.append(nil)
        envPtrs.append(nil)

        var outFD: Int32 = -1
        var errFD: Int32 = -1
        let pid: pid_t = argvPtrs.withUnsafeBufferPointer { argvBuf in
            envPtrs.withUnsafeBufferPointer { envBuf in
                cwd.withCString { cwdPtr in
                    pp_spawn(argvBuf.baseAddress, envBuf.baseAddress, cwdPtr, &outFD, &errFD)
                }
            }
        }
        guard pid > 0 else {
            if outFD >= 0 { close(outFD) }
            if errFD >= 0 { close(errFD) }
            let code = pid < 0 ? -Int32(pid) : Int32(ECHILD)
            throw StartError.spawnFailed(code)
        }
        let process = SidecarProcess(
            pid: pid, outFD: outFD, errFD: errFD,
            stdoutLimit: stdoutLimit, stderrTailLimit: stderrTailLimit,
            onLine: onLine, onFinish: onFinish
        )
        process.start()
        return process
    }

    private init(
        pid: pid_t, outFD: Int32, errFD: Int32,
        stdoutLimit: Int, stderrTailLimit: Int,
        onLine: @escaping (String) -> Void,
        onFinish: @escaping (RawOutcome) -> Void
    ) {
        self.pid = pid
        self.outFD = outFD
        self.errFD = errFD
        self.stdoutLimit = stdoutLimit
        self.stderrTailLimit = stderrTailLimit
        self.onLine = onLine
        self.onFinish = onFinish
        _ = fcntl(outFD, F_SETFL, fcntl(outFD, F_GETFL, 0) | O_NONBLOCK)
        _ = fcntl(errFD, F_SETFL, fcntl(errFD, F_GETFL, 0) | O_NONBLOCK)
    }

    private func start() {
        let outSource = DispatchSource.makeReadSource(fileDescriptor: outFD, queue: ioQueue)
        let outFD = self.outFD
        outSource.setEventHandler { [weak self] in self?.drainOut() }
        outSource.setCancelHandler { close(outFD) }
        self.outSource = outSource

        let errSource = DispatchSource.makeReadSource(fileDescriptor: errFD, queue: ioQueue)
        let errFD = self.errFD
        errSource.setEventHandler { [weak self] in self?.drainErr() }
        errSource.setCancelHandler { close(errFD) }
        self.errSource = errSource

        outSource.resume()
        errSource.resume()

        let pid = self.pid
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            var status: Int32 = 0
            while true {
                let rc = waitpid(pid, &status, 0)
                if rc == -1 && errno == EINTR { continue }
                if rc == -1 { status = 0 }
                break
            }
            self?.ioQueue.async { self?.handleWaitStatus(status) }
        }
    }

    /// Ask the child's process group to terminate: SIGTERM, then SIGKILL after 2s.
    func cancel() {
        cancelLock.lock()
        let first = !cancelRequested
        cancelRequested = true
        cancelLock.unlock()
        guard first else { return }
        _ = pp_kill_group(pid, SIGTERM)
        let pid = self.pid
        ioQueue.asyncAfter(deadline: .now() + .seconds(2)) { [weak self] in
            guard let self = self, !self.finished else { return }
            _ = pp_kill_group(pid, SIGKILL)
        }
    }

    // MARK: - Wait / finish

    private func handleWaitStatus(_ status: Int32) {
        waitStatus = status
        maybeFinish()
    }

    private func maybeFinish() {
        guard !finished else { return }
        if waitStatus != nil && outClosed && errClosed {
            finish()
            return
        }
        if waitStatus != nil {
            // Grandchildren may keep the pipes open after the child exits; finish
            // anyway after a short grace period so the UI never hangs.
            ioQueue.asyncAfter(deadline: .now() + .milliseconds(300)) { [weak self] in
                guard let self = self, !self.finished, self.waitStatus != nil else { return }
                if !self.outClosed {
                    self.outClosed = true
                    self.outSource?.cancel()
                }
                if !self.errClosed {
                    self.errClosed = true
                    self.errSource?.cancel()
                }
                self.finish()
            }
        }
    }

    private func finish() {
        guard !finished, let status = waitStatus else { return }
        finished = true
        let signal = status & 0x7F
        let exitCode: Int32
        let exitSignal: Int32?
        if signal == 0 {
            exitCode = (status >> 8) & 0xFF
            exitSignal = nil
        } else {
            exitCode = 128 + signal
            exitSignal = signal
        }
        cancelLock.lock()
        let cancelled = cancelRequested
        cancelLock.unlock()
        let tail = String(decoding: stderrTail, as: UTF8.self)
        onFinish(RawOutcome(
            exitCode: exitCode,
            signal: exitSignal,
            stderrTail: tail,
            cancelled: cancelled,
            truncated: truncated
        ))
    }

    // MARK: - Pipe readers

    private func drainOut() {
        if outClosed { return }
        var buffer = [UInt8](repeating: 0, count: 65536)
        while true {
            let count = buffer.withUnsafeMutableBytes { read(outFD, $0.baseAddress, 65536) }
            if count > 0 {
                consumeStdout(Data(buffer[0..<count]))
            } else if count == 0 {
                finishOut()
                return
            } else if errno == EINTR {
                continue
            } else if errno == EAGAIN || errno == EWOULDBLOCK {
                return
            } else {
                finishOut()
                return
            }
        }
    }

    private func consumeStdout(_ data: Data) {
        if truncated { return }
        stdoutBytes += data.count
        if stdoutBytes > stdoutLimit {
            truncated = true
            _ = pp_kill_group(pid, SIGKILL)
            lineBuffer.removeAll(keepingCapacity: false)
            return
        }
        lineBuffer.append(data)
        var lineStart = lineBuffer.startIndex
        var index = lineBuffer.startIndex
        while index < lineBuffer.endIndex {
            if lineBuffer[index] == 0x0A {
                var lineEnd = index
                if lineEnd > lineStart && lineBuffer[lineBuffer.index(before: lineEnd)] == 0x0D {
                    lineEnd = lineBuffer.index(before: lineEnd)
                }
                emitLine(lineBuffer[lineStart..<lineEnd])
                lineStart = lineBuffer.index(after: index)
            }
            index = lineBuffer.index(after: index)
        }
        if lineStart > lineBuffer.startIndex {
            lineBuffer = Data(lineBuffer[lineStart...])
        }
    }

    private func emitLine(_ bytes: Data) {
        let text = String(decoding: bytes, as: UTF8.self)
        guard !text.trimmingCharacters(in: .whitespaces).isEmpty else { return }
        onLine(text)
    }

    private func finishOut() {
        if outClosed { return }
        if !truncated && !lineBuffer.isEmpty {
            emitLine(lineBuffer)
        }
        lineBuffer.removeAll()
        outClosed = true
        outSource?.cancel()
        maybeFinish()
    }

    private func drainErr() {
        if errClosed { return }
        var buffer = [UInt8](repeating: 0, count: 65536)
        while true {
            let count = buffer.withUnsafeMutableBytes { read(errFD, $0.baseAddress, 65536) }
            if count > 0 {
                stderrTail.append(contentsOf: buffer[0..<count])
                if stderrTail.count > stderrTailLimit {
                    stderrTail.removeFirst(stderrTail.count - stderrTailLimit)
                }
            } else if count == 0 {
                finishErr()
                return
            } else if errno == EINTR {
                continue
            } else if errno == EAGAIN || errno == EWOULDBLOCK {
                return
            } else {
                finishErr()
                return
            }
        }
    }

    private func finishErr() {
        if errClosed { return }
        errClosed = true
        errSource?.cancel()
        maybeFinish()
    }
}
