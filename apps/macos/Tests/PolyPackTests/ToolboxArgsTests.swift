import XCTest
@testable import PolyPack

final class ToolboxArgsTests: XCTestCase {
    // MARK: - Clean

    func testCleanArgs() throws {
        XCTAssertEqual(
            ToolboxArgs.CleanSelection.defaultSelection,
            ToolboxArgs.CleanSelection(cache: true, artifacts: true, packages: true, all: false)
        )
        XCTAssertEqual(
            try ToolboxArgs.cleanArgs(ToolboxArgs.CleanSelection.defaultSelection, yes: false),
            ["clean", "--cache", "--artifacts"]
        )
        XCTAssertEqual(
            try ToolboxArgs.cleanArgs(ToolboxArgs.CleanSelection.defaultSelection, yes: true),
            ["clean", "--cache", "--artifacts", "--yes"]
        )
        XCTAssertEqual(
            try ToolboxArgs.cleanArgs(ToolboxArgs.CleanSelection(cache: true, artifacts: false, packages: false, all: false), yes: false),
            ["clean", "--cache"]
        )
        XCTAssertEqual(
            try ToolboxArgs.cleanArgs(ToolboxArgs.CleanSelection(cache: false, artifacts: true, packages: false, all: false), yes: false),
            ["clean", "--artifacts"]
        )
        XCTAssertEqual(
            try ToolboxArgs.cleanArgs(ToolboxArgs.CleanSelection(cache: false, artifacts: false, packages: true, all: false), yes: false),
            ["clean", "--artifacts"]
        )
        XCTAssertEqual(
            try ToolboxArgs.cleanArgs(ToolboxArgs.CleanSelection(cache: false, artifacts: false, packages: false, all: true), yes: false),
            ["clean", "--all"]
        )
        XCTAssertEqual(
            try ToolboxArgs.cleanArgs(ToolboxArgs.CleanSelection(cache: true, artifacts: true, packages: true, all: true), yes: true),
            ["clean", "--all", "--yes"]
        )
        XCTAssertThrowsError(try ToolboxArgs.cleanArgs(ToolboxArgs.CleanSelection(), yes: false))
        XCTAssertThrowsError(try ToolboxArgs.cleanArgs(ToolboxArgs.CleanSelection(), yes: true))
    }

    func testScanAndHookArgs() throws {
        XCTAssertEqual(try ToolboxArgs.scanArgs(dir: " /p ", history: true), ["scan", "--dir", "/p", "--history"])
        XCTAssertEqual(try ToolboxArgs.scanArgs(dir: "/p", history: false), ["scan", "--dir", "/p"])
        XCTAssertThrowsError(try ToolboxArgs.scanArgs(dir: " ", history: false))
        XCTAssertThrowsError(try ToolboxArgs.scanArgs(dir: "https://x/p", history: true))
        XCTAssertEqual(try ToolboxArgs.installHookArgs(dir: " /p "), ["scan", "--dir", "/p", "--install-hook"])
        XCTAssertThrowsError(try ToolboxArgs.installHookArgs(dir: ""))
    }

    // MARK: - Dev preview

    func testDevConfigValidationAndArgs() throws {
        XCTAssertEqual(ToolboxArgs.defaultHost, "127.0.0.1")
        XCTAssertEqual(ToolboxArgs.defaultPort, 5173)

        let ok = try ToolboxArgs.validateDevConfig(host: " 127.0.0.1 ", port: " 5173 ")
        XCTAssertEqual(ok.host, "127.0.0.1")
        XCTAssertEqual(ok.port, 5173)
        XCTAssertEqual(try ToolboxArgs.validateDevConfig(host: "localhost", port: "1").port, 1)
        XCTAssertEqual(try ToolboxArgs.validateDevConfig(host: "0.0.0.0", port: "65535").port, 65535)

        for host in ["", "   ", "::1", "[::1]", "a b", "a/b", "a\\b", "a@b", "a#b", "a?b", "a:b", "a\"b", "a'b", "a\tb"] {
            XCTAssertThrowsError(try ToolboxArgs.validateDevConfig(host: host, port: "5173"), "expected host rejection for \(host)")
        }
        for port in ["", "   ", "0", "65536", "-1", "abc", "12.5"] {
            XCTAssertThrowsError(try ToolboxArgs.validateDevConfig(host: "127.0.0.1", port: port), "expected port rejection for \(port)")
        }
        XCTAssertEqual(try ToolboxArgs.validateDevConfig(host: "127.0.0.1", port: "5173 ").port, 5173)

        XCTAssertEqual(
            try ToolboxArgs.devArgs(configPath: "/p/polypack.toml", host: "127.0.0.1", port: "5173"),
            ["dev", "--config", "/p/polypack.toml", "--host", "127.0.0.1", "--port", "5173"]
        )
        XCTAssertThrowsError(try ToolboxArgs.devArgs(configPath: "", host: "127.0.0.1", port: "5173"))
        XCTAssertThrowsError(try ToolboxArgs.devArgs(configPath: "c", host: "", port: "5173"))
        XCTAssertThrowsError(try ToolboxArgs.devArgs(configPath: "c", host: "127.0.0.1", port: "0"))
    }

    // MARK: - Device preview

    func testValidateDeviceExpr() throws {
        let aliased = try ToolboxArgs.validateDeviceExpr(" firebase/pixel-7/android ")
        XCTAssertEqual(aliased.expr, "firebase/pixel-7/android")
        XCTAssertEqual(aliased.provider, "firebase-test-lab")
        XCTAssertEqual(aliased.deviceId, "pixel-7")

        let canonical = try ToolboxArgs.validateDeviceExpr("firebase-test-lab/pixel-7/android/14")
        XCTAssertEqual(canonical.expr, "firebase-test-lab/pixel-7/android/14")
        XCTAssertEqual(canonical.provider, "firebase-test-lab")
        XCTAssertEqual(canonical.deviceId, "pixel-7")

        XCTAssertEqual(try ToolboxArgs.validateDeviceExpr("browserstack/iPhone 14/iOS-16").provider, "browserstack-app-automate")
        XCTAssertEqual(try ToolboxArgs.validateDeviceExpr("browserstack-app-automate/iPhone 14/iOS-16").deviceId, "iPhone 14")
        XCTAssertEqual(try ToolboxArgs.validateDeviceExpr("aws/device-1/android").provider, "aws-device-farm")
        XCTAssertEqual(try ToolboxArgs.validateDeviceExpr("aws-device-farm/device-1/android").provider, "aws-device-farm")
        XCTAssertEqual(try ToolboxArgs.validateDeviceExpr("self/local-1/linux").provider, "self-hosted")
        XCTAssertEqual(try ToolboxArgs.validateDeviceExpr("self-hosted/local-1/linux/desktop").provider, "self-hosted")

        for bad in [
            "", "   ", "firebase/dev", "firebase/dev/android/extra/more", "unknown/dev/android",
            "firebase//android", "firebase/../android", "firebase/./android",
            "firebase/dev/..", "firebase/dev/.", "firebase/dev/os/..",
            "firebase/dev/a\tb", "firebase/dev\\x/android", "Firebase/dev/android"
        ] {
            XCTAssertThrowsError(try ToolboxArgs.validateDeviceExpr(bad), "expected device expr rejection for \(bad)")
        }
    }

    func testPreviewArgs() throws {
        XCTAssertEqual(
            try ToolboxArgs.previewArgs(devices: ["firebase/dev/android"]),
            ["preview", "--dry-run", "--device", "firebase/dev/android", "--timeout", "900", "--at", "0"]
        )
        XCTAssertEqual(
            try ToolboxArgs.previewArgs(
                devices: [" firebase/dev/android ", "browserstack/phone/iOS-16/ios", "  "],
                timeout: " 600 ", at: " 120 "
            ),
            [
                "preview", "--dry-run",
                "--device", "firebase/dev/android",
                "--device", "browserstack/phone/iOS-16/ios",
                "--timeout", "600", "--at", "120"
            ]
        )
        XCTAssertEqual(
            try ToolboxArgs.previewArgs(devices: ["firebase/dev/android"], timeout: "600", at: "  "),
            ["preview", "--dry-run", "--device", "firebase/dev/android", "--timeout", "600", "--at", "0"]
        )
        XCTAssertEqual(
            try ToolboxArgs.previewArgs(
                devices: ["firebase/dev1/android", "firebase/dev2/android", "aws/dev1/android"],
                timeout: "1", at: "0"
            ),
            [
                "preview", "--dry-run",
                "--device", "firebase/dev1/android",
                "--device", "firebase/dev2/android",
                "--device", "aws/dev1/android",
                "--timeout", "1", "--at", "0"
            ]
        )

        XCTAssertThrowsError(try ToolboxArgs.previewArgs(devices: ["firebase/dev/android", "firebase-test-lab/dev/android"]))
        XCTAssertThrowsError(try ToolboxArgs.previewArgs(devices: ["aws/dev/ios", "aws-device-farm/dev/ios/android"]))
        XCTAssertThrowsError(try ToolboxArgs.previewArgs(devices: []))
        XCTAssertThrowsError(try ToolboxArgs.previewArgs(devices: ["  ", ""]))
        XCTAssertThrowsError(try ToolboxArgs.previewArgs(devices: ["bad"]))
        for timeout in ["", "   ", "0", "-5", "abc", "1.5"] {
            XCTAssertThrowsError(try ToolboxArgs.previewArgs(devices: ["firebase/dev/android"], timeout: timeout), "expected timeout rejection for \(timeout)")
        }
        for at in ["-1", "abc", "1.5"] {
            XCTAssertThrowsError(try ToolboxArgs.previewArgs(devices: ["firebase/dev/android"], at: at), "expected at rejection for \(at)")
        }
        XCTAssertThrowsError(try ToolboxArgs.previewArgs(
            devices: ["firebase/dev/android"], timeout: "100", at: String(Int.max - 10)
        ))
        XCTAssertThrowsError(try ToolboxArgs.previewArgs(
            devices: ["firebase/dev/android"], timeout: "100", at: String(Int.max)
        ))
    }
}
