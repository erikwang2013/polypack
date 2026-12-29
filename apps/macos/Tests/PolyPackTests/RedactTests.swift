import XCTest
@testable import PolyPack

final class RedactTests: XCTestCase {
    func testScrubPem() {
        let pem = "before\n-----BEGIN PRIVATE KEY-----\nMIIEow\nabc\n-----END PRIVATE KEY-----\nafter" // POLYPACK_TEST_FIXTURE
        XCTAssertEqual(Redact.scrubPem(pem), "before\n<redacted-pem>\nafter")
        let rsa = "x\n-----BEGIN RSA PRIVATE KEY-----\nsecret\n-----END RSA PRIVATE KEY-----\ny" // POLYPACK_TEST_FIXTURE
        XCTAssertEqual(Redact.scrubPem(rsa), "x\n<redacted-pem>\ny")
        XCTAssertEqual(
            Redact.scrubPem("-----BEGIN PRIVATE KEY-----\nunterminated"), // POLYPACK_TEST_FIXTURE
            "<redacted-pem>"
        )
        let publicKey = "-----BEGIN PUBLIC KEY-----\nabc\n-----END PUBLIC KEY-----"
        XCTAssertEqual(Redact.scrubSecrets(publicKey), publicKey)
    }

    func testScrubURLUserinfo() {
        XCTAssertEqual(Redact.scrubURLUserinfo("https://user:pass@host/x"), "https://<redacted>@host/x")
        XCTAssertEqual(Redact.scrubURLUserinfo("https://token@host/x"), "https://token@host/x")
        XCTAssertEqual(Redact.scrubURLUserinfo("https://host:8080/x"), "https://host:8080/x")
        XCTAssertEqual(
            Redact.scrubURLUserinfo("postgres://u:p@db.example:5432/db?x=1"),
            "postgres://<redacted>@db.example:5432/db?x=1"
        )
        XCTAssertEqual(
            Redact.scrubURLUserinfo("a https://u:p@h/x b"),
            "a https://<redacted>@h/x b"
        )
    }

    func testScrubKnownTokens() {
        XCTAssertEqual(
            Redact.scrubKnownTokens("token ghp_abcdefghijklmnopqrstuvwxyz0123456789 end"), // POLYPACK_TEST_FIXTURE
            "token <redacted> end"
        )
        XCTAssertEqual(Redact.scrubKnownTokens("ghp_short"), "ghp_short")
        XCTAssertEqual(Redact.scrubKnownTokens("AKIAABCDEFGHIJKLMNOP"), "<redacted>") // POLYPACK_TEST_FIXTURE
        XCTAssertEqual(Redact.scrubKnownTokens("AKIA123"), "AKIA123")
        XCTAssertEqual(Redact.scrubKnownTokens("sk-12345678901234567890"), "<redacted>")
        XCTAssertEqual(Redact.scrubKnownTokens("sk-short"), "sk-short")
        XCTAssertEqual(Redact.scrubKnownTokens("glpat-" + String(repeating: "a", count: 20)), "<redacted>")
        XCTAssertEqual(Redact.scrubKnownTokens("AIza" + String(repeating: "A", count: 35)), "<redacted>")
        XCTAssertEqual(Redact.scrubKnownTokens("github_pat_" + String(repeating: "b", count: 22)), "<redacted>")
        XCTAssertEqual(Redact.scrubKnownTokens("xghp_abcdefghijklmnopqrstuvwxyz"), "xghp_abcdefghijklmnopqrstuvwxyz")
        XCTAssertEqual(
            Redact.scrubKnownTokens("(ghp_abcdefghijklmnopqrstuvwxyz)"),
            "(<redacted>)"
        )
    }

    func testScrubBearer() {
        XCTAssertEqual(
            Redact.scrubBearer("Authorization: Bearer abc.def-123"),
            "Authorization: Bearer <redacted>"
        )
        XCTAssertEqual(Redact.scrubBearer("bearer xyz"), "bearer <redacted>")
        XCTAssertEqual(Redact.scrubBearer("Bearer, x"), "Bearer, x")
        XCTAssertEqual(Redact.scrubBearer("Bearer"), "Bearer")
        XCTAssertEqual(Redact.scrubBearer("Bearer "), "Bearer ")
        XCTAssertEqual(Redact.scrubBearer("XBearer tok"), "XBearer tok")
        XCTAssertEqual(Redact.scrubBearer("Bearer tok;next"), "Bearer <redacted>;next")
    }

    func testScrubSecretFlags() {
        XCTAssertEqual(Redact.scrubSecretFlags("--password value"), "--password <redacted>")
        XCTAssertEqual(Redact.scrubSecretFlags("--password=value"), "--password=value")
        XCTAssertEqual(Redact.scrubSecretFlags("--api-key abc123"), "--api-key <redacted>")
        XCTAssertEqual(Redact.scrubSecretFlags("--token"), "--token")
        XCTAssertEqual(
            Redact.scrubSecretFlags("cmd --secret s3cr3t --verbose"),
            "cmd --secret <redacted> --verbose"
        )
        XCTAssertEqual(Redact.scrubSecretFlags("a--password x"), "a--password x")
        XCTAssertEqual(Redact.scrubSecrets("--password=value"), "--password=<redacted>")
    }

    func testScrubKeyValues() {
        XCTAssertEqual(Redact.scrubKeyValues("api_key = \"abc123\""), "api_key = \"<redacted>\"")
        XCTAssertEqual(Redact.scrubKeyValues("password: hunter2"), "password: <redacted>")
        XCTAssertEqual(Redact.scrubKeyValues("token => abc"), "token => <redacted>")
        XCTAssertEqual(Redact.scrubKeyValues("secret=abc, next=1"), "secret=<redacted>, next=1")
        XCTAssertEqual(Redact.scrubKeyValues("\"password\": \"x y\""), "\"password\": \"<redacted>\"")
        XCTAssertEqual(Redact.scrubKeyValues("API_TOKEN=abc&x=1"), "API_TOKEN=<redacted>&x=1")
        XCTAssertEqual(Redact.scrubKeyValues("config.auth.token = abc"), "config.auth.token = <redacted>")
        XCTAssertEqual(Redact.scrubKeyValues("name = \"polypack\""), "name = \"polypack\"")
        XCTAssertEqual(Redact.scrubKeyValues("my.naming = x"), "my.naming = x")
        XCTAssertEqual(Redact.scrubKeyValues("Authorization: Bearer <redacted>"), "Authorization: <redacted> <redacted>")
        XCTAssertEqual(Redact.scrubSecrets("build finished in 1.2s; 3 targets ok"), "build finished in 1.2s; 3 targets ok")
    }

    func testCombinedScrubSecrets() {
        let pemBegin = "-----BEGIN " + "PRIVATE KEY-----"
        let pemEnd = "-----END " + "PRIVATE KEY-----"
        let ghLine = "GITHUB_TOKEN=ghp_" + "abcdefghijklmnopqrstuvwxyz0123456789"
        let raw = """
        \(pemBegin)
        MIIEsecret
        \(pemEnd)
        GET https://alice:wonderland@api.example.com/v1
        Authorization: Bearer eyJhbGciOiJIUzI1NiJ9
        \(ghLine)
        run --password hunter2
        api_key = "sk-12345678901234567890"
        """
        let scrubbed = Redact.scrubSecrets(raw)
        for secret in [
            "MIIEsecret", "wonderland", "eyJhbGciOiJIUzI1NiJ9",
            "ghp_" + "abcdefghijklmnopqrstuvwxyz0123456789", "hunter2",
            "sk-12345678901234567890", "alice"
        ] {
            XCTAssertFalse(scrubbed.contains(secret), "secret leaked: \(secret)")
        }
        XCTAssertTrue(scrubbed.contains("<redacted-pem>"))
        XCTAssertTrue(scrubbed.contains("https://<redacted>@api.example.com/v1"))
        XCTAssertTrue(scrubbed.contains("Authorization: <redacted> <redacted>"))
        XCTAssertTrue(scrubbed.contains("GITHUB_TOKEN=<redacted>"))
        XCTAssertTrue(scrubbed.contains("run --password <redacted>"))
        XCTAssertTrue(scrubbed.contains("api_key = \"<redacted>\""))
        XCTAssertEqual(Redact.placeholder, "<redacted>")
    }
}
